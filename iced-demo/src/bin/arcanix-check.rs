//! Headless plugin package validator and registry exporter.
use orbit_settings::{
    i18n::{Arg, Localiser, PackSet},
    plugin_ui::{Report, Severity, check, schema_files},
};
use serde::{Serialize, Serializer};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

const EMIT: &str = "--emit-schema"; // i18n-ignore: CLI option
const JSON: &str = "--json"; // i18n-ignore: CLI option
const LANG: &str = "--lang"; // i18n-ignore: CLI option

enum Command {
    Check { root: PathBuf, json: bool },
    Emit(PathBuf),
}

fn parse(lang: &mut &'static str) -> Option<Command> {
    let mut args = env::args_os().skip(1);
    let first = args.next()?;
    let emit = first == EMIT;
    let path = if emit { args.next()? } else { first };
    if path.is_empty() || path.to_string_lossy().starts_with('-') {
        return None;
    }
    if emit {
        return args.next().is_none().then(|| Command::Emit(path.into()));
    }
    let mut json = false;
    while let Some(arg) = args.next() {
        match arg.to_str()? {
            JSON if !json => json = true,
            LANG if *lang == stringify!(system) => {
                *lang = match args.next()?.to_str()? {
                    stringify!(en) => stringify!(en),
                    stringify!(ru) => stringify!(ru),
                    _ => return None,
                };
            }
            _ => return None,
        }
    }
    Some(Command::Check {
        root: path.into(),
        json,
    })
}

fn emit(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    for (name, contents) in schema_files() {
        // Replace individual files atomically, never write through an old link.
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(contents.as_bytes())?;
        file.persist(dir.join(name))?;
    }
    Ok(())
}

#[derive(Serialize)]
struct Line<'a> {
    code: &'static str,
    severity: &'static str,
    file: &'a str,
    line: usize,
    col: usize,
    end_line: usize,
    end_col: usize,
    path: &'a [String],
    message: String,
    suggestion: Option<&'a str>,
}

impl<'a> Line<'a> {
    fn new(report: &'a Report, l: &Localiser) -> Self {
        let loc = report.location;
        Self {
            code: report.diag.kind.id().trim_start_matches("error-"), // i18n-ignore: stable diagnostic prefix
            severity: match report.severity {
                Severity::Error => stringify!(error),
                Severity::Warning => stringify!(warning),
                Severity::Observation => stringify!(observation),
            },
            file: &report.file,
            line: loc.line,
            col: loc.col,
            end_line: loc.end_line,
            end_col: loc.end_col,
            path: &report.component_path,
            message: l.diag(&report.diag),
            suggestion: report.suggestion.as_deref(),
        }
    }

    fn text(&self, out: &mut impl Write, l: &Localiser) -> io::Result<()> {
        write!(
            out,
            "{} {} {}:{}:{} [{}] {}",
            self.severity,
            self.code,
            self.file,
            self.line,
            self.col,
            self.path.join("/"),
            self.message
        )?;
        if let Some(name) = self.suggestion {
            // Suggestions are identifiers; omit Fluent's directional marks
            // so that the identifier can be copied straight into the XML.
            let hint = l.t(
                "check-cli-suggestion",
                &[(stringify!(name), Arg::S(name.into()))],
            );
            write!(out, " ({})", hint.replace(['\u{2068}', '\u{2069}'], ""))?;
        }
        writeln!(out)
    }
}

fn output(reports: &[Report], json: bool, l: &Localiser) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    let lines = reports.iter().map(|r| Line::new(r, l));
    if json {
        serde_json::Serializer::new(&mut out).collect_seq(lines)?;
        writeln!(out)?;
    } else {
        for line in lines {
            line.text(&mut out, l)?;
        }
    }
    out.flush()
}

fn run(command: Command, l: &Localiser) -> io::Result<ExitCode> {
    match command {
        Command::Check { root, json } => {
            let reports = check(&root);
            output(&reports, json, l)?;
            if reports.iter().any(|r| r.severity == Severity::Error) {
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Emit(dir) => emit(&dir)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let mut lang = stringify!(system);
    let command = parse(&mut lang);
    let os = sys_locale::get_locales().collect::<Vec<_>>();
    let l = Localiser::new(lang, &os, &PackSet::builtin());
    let Some(command) = command else {
        eprintln!("{}", l.t("check-cli-usage", &[]));
        return ExitCode::from(2);
    };
    run(command, &l).unwrap_or_else(|_| {
        eprintln!("{}", l.t("check-cli-output-failed", &[]));
        ExitCode::FAILURE
    })
}

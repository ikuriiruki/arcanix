//! A source-level tripwire for accidental stock styling. Macro expansion and
//! type resolution still require review.
use std::path::Path;
fn allowed(source: &str) -> bool {
    let mut it = source.chars().peekable();
    let mut code = String::new();
    while let Some(c) = it.next() {
        match (c, it.peek()) {
            ('/', Some('/')) => {
                it.by_ref().take_while(|c| *c != '\n').for_each(drop);
            }
            ('/', Some('*')) => {
                it.next();
                while let Some(x) = it.next() {
                    if x == '*' && it.peek() == Some(&'/') {
                        it.next();
                        break;
                    }
                }
            }
            ('"', _) => {
                while let Some(x) = it.next() {
                    if x == '\\' {
                        it.next();
                    } else if x == '"' {
                        break;
                    }
                }
            }
            _ => code.push(c),
        }
    }
    let words = code
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '*')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>();
    let compact = code.split_whitespace().collect::<String>();
    if [
        ".style(",
        "Color::",
        "Font::",
        "Theme::Dark",
        "Theme::Light",
        "color!(",
    ]
    .iter()
    .any(|s| compact.contains(s))
    {
        return false;
    }
    let mut aliases = vec!["iced"];
    for part in code.split(';') {
        let tokens = part
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '*')
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>();
        if let Some(start) = tokens.iter().position(|t| *t == "use")
            && tokens.get(start + 1).is_some_and(|t| aliases.contains(t))
        {
            let tokens = &tokens[start..];
            for pair in tokens.windows(2) {
                if pair[0] == "as" {
                    aliases.push(pair[1])
                }
            }
            if tokens.iter().any(|x| {
                matches!(
                    *x,
                    "button" | "checkbox" | "slider" | "toggler" | "*" | "Color" | "Font"
                )
            }) {
                return false;
            }
        }
    }
    !words.windows(2).any(|p| {
        (aliases.contains(&p[0]) || p[0] == "widget")
            && matches!(p[1], "button" | "slider" | "checkbox" | "toggler")
    })
}
#[test]
fn patterns() {
    for s in [
        "use iced::widget::{\nbutton as b};",
        "use iced::widget as w; w::slider()",
        "x.style (move |_| 0)",
        "#[cfg(test)] mod tests{} Color::BLACK",
        "use iced::widget::*;",
    ] {
        assert!(!allowed(s), "{s}")
    }
    assert!(allowed(
        "use orbit_settings::theme::widget::*; // Color::BLACK\n let s=\".style(\";"
    ))
}
#[test]
fn no_raw_styles() {
    fn visit(p: &Path) {
        for e in std::fs::read_dir(p).unwrap() {
            let f = e.unwrap().path();
            if ["src/theme", "src/main.rs", "src/bin/orbit-glass.rs"]
                .iter()
                .any(|s| f == Path::new(s))
            {
                continue;
            }
            if f.is_dir() {
                visit(&f)
            } else if f.extension().is_some_and(|x| x == "rs") {
                assert!(
                    allowed(&std::fs::read_to_string(&f).unwrap()),
                    "check {}",
                    f.display()
                )
            }
        }
    }
    visit(Path::new("src"))
}

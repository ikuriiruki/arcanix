//! Package checks are pure consumers of the loader, compiler and renderer.
//! No second reads, plugin calls, UI objects or changes to the profile.
use super::{
    Report, Scope, Severity, Snapshot, View, compile, read_package, render::render_fixture,
};
use crate::theme::{DiagKind, builtin_plugin_values};
use std::{
    collections::{HashMap, hash_map::Entry},
    path::Path,
};

pub fn check(root: &Path) -> Vec<Report> {
    let files = match read_package(root) {
        Ok(files) => files,
        Err(reports) => return reports,
    };
    let (pkg, mut reports) = compile(files);
    let Some(pkg) = pkg else {
        return reports;
    };

    check_compiled(&pkg, &mut reports);
    reports
}

/// Append fixture checks to a successful compilation's diagnostics. The
/// preview checks exactly the same package it displays, without reopening it.
pub fn check_compiled(pkg: &super::Package, reports: &mut Vec<Report>) {
    // Both maps are ordered and bounded by the package limits. Each render
    // returns at most one error. Do not flood the CLI with identical reports
    // when several fixtures exercise the same source site and call chain.
    let themes = builtin_plugin_values();
    for (name, template) in &pkg.windows {
        let local = template.initial_local();
        let mut seen = HashMap::<_, usize>::new();
        let cases = pkg
            .fixtures
            .values()
            .flat_map(|f| themes.iter().map(move |t| (f, t)));
        for (fixture, theme) in cases {
            let scope = Scope {
                snapshot: &fixture.snapshot,
                local: &local,
                settings: &fixture.settings,
                theme,
            };
            let View::Error(report) = render_fixture(pkg, name, &scope) else {
                continue;
            };
            if matches!(fixture.snapshot, Snapshot::Error)
                && report.diag.kind == DiagKind::UiUnavailable
            {
                continue;
            }
            let site = (
                report.diag.kind.id(),
                report.file.clone(),
                report.range.clone(),
                report.component_path.clone(),
            );
            match seen.entry(site) {
                Entry::Vacant(entry) => {
                    entry.insert(reports.len());
                    reports.push(report);
                }
                Entry::Occupied(entry) if report.severity == Severity::Error => {
                    // More than one expression can occupy a single source
                    // range (e.g. JSON Fluent arguments). Keep a strict
                    // failure no matter which fixture was evaluated first.
                    reports[*entry.get()] = report;
                }
                _ => {}
            }
        }
    }
}

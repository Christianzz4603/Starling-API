//! Command line for `sapi-surface`.
//!
//! ```text
//! sapi-surface summary SURFACE.json
//! sapi-surface compare A.json B.json [A_NAME B_NAME]
//! sapi-surface gen-spec STARLING.json SUNRISE.json ROOT STARLING_NAME SUNRISE_NAME
//! ```

use sapi_surface::generate::{self, LIFECYCLE_HOOKS};
use sapi_surface::portable::{portable_hooks, Spec};
use sapi_surface::{compare, Surface};
use std::process::ExitCode;

fn load(path: &str) -> Result<Surface, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    Surface::from_json(&text).map_err(|e| format!("{path}: {e}"))
}

fn run(args: &[String]) -> Result<String, String> {
    match args.first().map(String::as_str) {
        Some("summary") if args.len() == 2 => {
            let surface = load(&args[1])?;
            let mut text = format!("items: {}\n\n| Kind | Count |\n| --- | ---: |\n", surface.len());
            for (kind, count) in surface.counts_by_kind() {
                text.push_str(&format!("| {kind} | {count} |\n"));
            }
            text.push_str("\n| Domain | server | client | both |\n| --- | ---: | ---: | ---: |\n");
            for (domain, sides) in surface.hooks_by_domain() {
                let n = |side: &str| sides.get(side).copied().unwrap_or(0);
                text.push_str(&format!("| {domain} | {} | {} | {} |\n", n("server"), n("client"), n("both")));
            }
            Ok(text)
        }
        Some("compare") if args.len() == 3 || args.len() == 5 => {
            let (a, b) = (load(&args[1])?, load(&args[2])?);
            let (a_name, b_name) = if args.len() == 5 { (args[3].as_str(), args[4].as_str()) } else { ("A", "B") };
            Ok(compare(&a, &b).to_markdown(a_name, b_name))
        }
        Some("gen-spec") if args.len() == 6 => {
            let (a, b) = (load(&args[1])?, load(&args[2])?);
            let (root, a_name, b_name) = (std::path::Path::new(&args[3]), args[4].as_str(), args[5].as_str());
            let spec = Spec::new(a_name, b_name, portable_hooks(&a, &b, &LIFECYCLE_HOOKS));
            let write = |path: &str, text: String| -> Result<(), String> {
                let target = root.join(path);
                if let Some(dir) = target.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                std::fs::write(&target, text).map_err(|e| format!("{}: {e}", target.display()))
            };
            write("spec/portable-hooks.json", spec.to_text())?;
            write("docs/portable-hooks.md", generate::coverage_doc(&spec.portable(), a_name, b_name))?;
            Ok(format!("{} portable hooks written ({:?})\n", spec.hooks.len(), spec.report))
        }
        _ => Err("usage: sapi-surface summary SURFACE.json | compare A.json B.json [A_NAME B_NAME] | gen-spec STARLING.json SUNRISE.json ROOT STARLING_NAME SUNRISE_NAME".to_owned()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

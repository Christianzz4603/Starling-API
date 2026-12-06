//! Command line for `sapi-surface`.
//!
//! ```text
//! sapi-surface summary SURFACE.json
//! sapi-surface compare A.json B.json [A_NAME B_NAME]
//! sapi-surface gen-spec STARLING.json SUNRISE.json ROOT STARLING_NAME SUNRISE_NAME
//! sapi-surface inject-report POINTS.json BUILD_NAME
//! sapi-surface inject-list POINTS.json DOMAIN
//! sapi-surface inject-rows POINTS.json NAME[:head|return|replace]...
//! sapi-surface inject-glue POINTS.json NAME[:head|return]...
//! sapi-surface gen-native STARLING.json ROOT GAME_NAME
//! sapi-surface mixin-report INTERNALS.json POINTS.json BUILD_NAME
//! sapi-surface mixin-list INTERNALS.json DOMAIN [TEXT [POINTS.json]]
//! ```

use sapi_surface::generate::{self, LIFECYCLE_HOOKS};
use sapi_surface::inject;
use sapi_surface::mixin;
use sapi_surface::native;
use sapi_surface::portable::{portable_hooks, Spec};
use sapi_surface::{compare, Surface};
use std::process::ExitCode;

fn load_points(path: &str) -> Result<inject::Catalog, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    inject::Catalog::parse(&text).map_err(|e| format!("{path}: {e}"))
}

fn load_internals(path: &str) -> Result<mixin::Targets, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    mixin::Targets::parse(&text).map_err(|e| format!("{path}: {e}"))
}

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
        Some("inject-report") if args.len() == 3 => {
            let catalog = load_points(&args[1])?;
            Ok(inject::report_doc(&catalog, &args[2]))
        }
        Some("inject-list") if args.len() == 3 => {
            let catalog = load_points(&args[1])?;
            let mut lines: Vec<String> = catalog
                .listenable()
                .filter(|p| inject::point_domain(&p.target) == args[2])
                .map(|p| format!("{}\t{}", p.name, p.target))
                .collect();
            lines.sort();
            Ok(lines.join("\n") + "\n")
        }
        Some("inject-rows") if args.len() >= 3 => {
            let catalog = load_points(&args[1])?;
            let requests = args[2..].iter().map(|r| inject::Request::parse(r)).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
            let rows = inject::select(&catalog, &requests).map_err(|e| e.to_string())?;
            Ok(rows.iter().map(inject::Row::toml).collect::<Vec<_>>().join("\n"))
        }
        Some("inject-glue") if args.len() >= 3 => {
            let catalog = load_points(&args[1])?;
            let requests = args[2..].iter().map(|r| inject::Request::parse(r)).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
            inject::glue(&catalog, &requests).map_err(|e| e.to_string())
        }
        Some("gen-native") if args.len() == 4 => {
            let surface = load(&args[1])?;
            let root = std::path::Path::new(&args[2]);
            let portable_path = root.join("spec/portable-hooks.json");
            let text = std::fs::read_to_string(&portable_path).map_err(|e| format!("{}: {e}", portable_path.display()))?;
            let portable = Spec::from_text(&text).map_err(|e| e.to_string())?;
            let mut skip: Vec<&str> = LIFECYCLE_HOOKS.to_vec();
            skip.extend(portable.hooks.iter().map(|h| h.name.as_str()));
            let spec = native::native_hooks(&args[3], &surface, &skip);
            let write = |path: &str, text: String| -> Result<(), String> {
                let target = root.join(path);
                if let Some(dir) = target.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                std::fs::write(&target, text).map_err(|e| format!("{}: {e}", target.display()))
            };
            write("spec/starling-native-hooks.json", spec.to_text())?;
            write("docs/native-hooks.md", native::coverage_doc(&spec))?;
            Ok(format!("{} native hooks written ({:?})\n", spec.hooks.len(), spec.report))
        }
        Some("mixin-report") if args.len() == 4 => {
            let targets = load_internals(&args[1])?;
            let points = load_points(&args[2])?;
            Ok(mixin::report_doc(&targets, &points, &args[3]))
        }
        Some("mixin-list") if (3..=5).contains(&args.len()) => {
            let mut targets = load_internals(&args[1])?;
            if let Some(points) = args.get(4) {
                let points = load_points(points)?;
                targets.mark_replaceable(points.all().iter().map(|p| p.target.as_str()));
            }
            let text = args.get(3).map_or("", String::as_str);
            let mut lines: Vec<&str> = targets
                .open()
                .map(|t| t.path.as_str())
                .filter(|path| inject::point_domain(path) == args[2] && path.contains(text))
                .collect();
            lines.sort_unstable();
            Ok(lines.join("\n") + "\n")
        }
        _ => Err("usage: sapi-surface summary SURFACE.json | compare A.json B.json [A_NAME B_NAME] | inject-report POINTS.json BUILD_NAME | inject-list POINTS.json DOMAIN | inject-rows POINTS.json NAME[:head|return|replace]... | inject-glue POINTS.json NAME[:head|return]... | gen-native STARLING.json ROOT GAME_NAME | mixin-report INTERNALS.json POINTS.json BUILD_NAME | mixin-list INTERNALS.json DOMAIN [TEXT [POINTS.json]] | gen-spec STARLING.json SUNRISE.json ROOT STARLING_NAME SUNRISE_NAME".to_owned()),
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

use ui_test::custom_flags::edition::Edition;
use ui_test::dependencies::DependencyBuilder;
use ui_test::spanned::Spanned;
use ui_test::{Args, CommandBuilder, Config, Match, error_on_output_conflict};

use std::env::{self, var_os};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use cga_data::cmd::{DriverInput, LintConfig};

pub(crate) mod graph_diff;
pub(crate) mod status_emitter;
pub(crate) mod ui;
pub(crate) mod ui_cargo;

pub(crate) struct TestContext {
    args: Args,

    /// Path to which store actual file output (like for bless) when a test fails.
    path_for_actual: Option<PathBuf>,
}

/// Env variable for outputting actual output files when test output differs from reference materials.
const CGA_PATH_FOR_ACTUAL_STR: &str = "CGA_PATH_FOR_ACTUAL";

impl TestContext {
    pub fn new() -> Self {
        let mut args = Args::test().unwrap();
        args.bless |= var_os("RUSTC_BLESS").is_some_and(|v| v != "0");

        Self {
            args,
            path_for_actual: var_os(CGA_PATH_FOR_ACTUAL_STR).map(PathBuf::from),
        }
    }

    pub fn base_config(&self, test_dir: &str, mandatory_annotations: bool) -> Config {
        let target_dir = PathBuf::from(var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into()));
        let mut config = Config {
            output_conflict_handling: error_on_output_conflict,
            // Pre-fill filters with TESTNAME; will be later extended with `self.args`.
            filter_files: env::var("TESTNAME")
                .map(|filters| {
                    filters
                        .split(',')
                        // Make sure that if TESTNAME is empty we produce the empty list here,
                        // not a list containing an empty string.
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            target: None,
            bless_command: Some("cargo uibless".into()),
            out_dir: target_dir.join("ui_test"),
            ..Config::rustc(Path::new("tests").join(test_dir))
        };

        let defaults = config.comment_defaults.base();
        defaults.set_custom("edition", Edition("2024".into()));
        defaults.set_custom(
            "dependencies",
            DependencyBuilder {
                program: {
                    let mut p = CommandBuilder::cargo();

                    // Override to check instead of build.
                    p.args = vec![
                        "check".into(),
                        "--color=never".into(),
                        "--quiet".into(),
                        "--jobs".into(),
                        "1".into(),
                    ];

                    p.envs.push((
                        "RUSTFLAGS".into(),
                        Some("-Zalways-encode-mir -Zhint-mostly-unused".into()),
                    ));
                    p
                },
                crate_manifest_path: Path::new("cga_test_deps").join("Cargo.toml"),
                build_std: Some("".into()),
                bless_lockfile: self.args.bless,
            },
        );
        defaults.exit_status = None.into();
        if mandatory_annotations {
            defaults.require_annotations = Some(Spanned::dummy(true)).into();
        } else {
            defaults.require_annotations = None.into();
        }
        defaults.diagnostic_code_prefix = Some(Spanned::dummy("cga::".into())).into();
        config.with_args(&self.args);

        let sysroot_filter = (Match::from(get_rustc_sysroot().as_path()), b"rustc-sysroot".to_vec());
        let defaults = config.comment_defaults.base();
        defaults.normalize_stderr.push(sysroot_filter.clone());
        defaults.normalize_stdout.push(sysroot_filter);
        config.filter("cga-emit:.*\n", "");

        config.program.args.extend(
            [
                "--emit=metadata",
                "-Aunused",
                "-Ainternal_features",
                "-Zui-testing",
                "-Zdeduplicate-diagnostics=no",
                "-Zalways-encode-mir",
                "-Zhint-mostly-unused",
                "-Dwarnings",
            ]
            .map(OsString::from),
        );

        let cga_input = serde_json::to_string(&DriverInput {
            lint: Some(LintConfig::default()),
            extract: true,
        })
        .unwrap();

        config.program.envs.extend([
            // Prevent rustc from creating `rustc-ice-*` files the console output is enough.
            ("RUSTC_ICE".into(), Some("0".into())),
            ("CGA_INPUT".into(), Some(cga_input.into())),
        ]);

        if let Some(host_libs) = option_env!("HOST_LIBS") {
            let deps_dir = Path::new(host_libs).join("deps");

            if deps_dir.exists() {
                let dep = format!("-Ldependency={}", deps_dir.display());
                config.program.args.push(dep.into());
            } else {
                // If `/deps` does not exist, assume Cargo v2 build-dir layout
                let build_dir = Path::new(host_libs).join("build");
                let dependencies = discover_out_dirs(&build_dir);

                for dep in dependencies {
                    let dep = format!("-Ldependency={}", dep.display());
                    config.program.args.push(dep.into());
                }
            }
        }

        config.program.program = PathBuf::from(env!("CARGO_BIN_EXE_cga-driver"));

        config
    }
}

/// Gets all of the `out` dirs in a given Cargo `build-dir/<profile>/build` dir.
fn discover_out_dirs(dir: &Path) -> Vec<PathBuf> {
    if !dir.exists() {
        return Vec::new();
    }

    let read_dir = |path: &Path| path.read_dir().ok().into_iter().flatten().filter_map(Result::ok);
    dir.read_dir()
        .unwrap_or_else(|e| panic!("Couldn't read {}: {}", dir.display(), e))
        .map(|e| e.unwrap())
        .flat_map(|e| read_dir(&e.path()))
        .flat_map(|e| read_dir(&e.path()))
        .map(|e| e.path())
        .filter(|path| path.ends_with("out"))
        .collect::<Vec<_>>()
}

fn get_rustc_sysroot() -> PathBuf {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = Command::new(rustc)
        .args(["--print", "sysroot"])
        .output()
        .expect("Failed to run rustc");

    let sysroot_str = String::from_utf8(output.stdout).expect("Invalid UTF-8 output from rustc");

    PathBuf::from(sysroot_str.trim())
}

fn test_to_output_path(per_test_output_dir: impl AsRef<Path>, test_path: impl AsRef<Path>, extension: &str) -> PathBuf {
    per_test_output_dir
        .as_ref()
        .join(test_path.as_ref().file_stem().unwrap())
        .with_extension(extension)
}

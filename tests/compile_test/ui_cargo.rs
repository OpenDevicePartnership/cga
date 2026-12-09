use ui_test::{CommandBuilder, Match};

use std::env::{self};

use crate::compile_test::graph_diff::GraphDiff;
use crate::compile_test::status_emitter::WrappingStatusEmitter;
use crate::compile_test::{TestContext, test_to_output_path};

pub(crate) fn run(cx: &TestContext) {
    let mut config = cx.base_config("ui-cargo", false);
    config.comment_start = "#";
    config.program.input_file_flag = CommandBuilder::cargo().input_file_flag;
    config.program.out_dir_flag = CommandBuilder::cargo().out_dir_flag;
    config.program.args = vec![
        "cga".into(),
        "test".into(),
        "--quiet".into(),
        "--color=never".into(),
        "--locked".into(),
    ];
    config.program.envs.extend([
        ("RUSTFLAGS".into(), Some("-Dwarnings".into())),
        ("CARGO_INCREMENTAL".into(), Some("0".into())),
        ("CARGO_PROFILE_DEV_TRIM_PATHS".into(), Some("all".into())),
    ]);
    // We need to do this while we still have a rustc in the `program` field.
    config.fill_host_and_target().unwrap();
    config
        .program
        .program
        .set_file_name(if cfg!(windows) { "cargo-cga.exe" } else { "cargo-cga" });
    config.comment_defaults.base().custom.clear();

    let comments = config.comment_defaults.base();

    comments
        .normalize_stderr
        .push((Match::from(env::current_dir().unwrap().as_path()), b"$DIR".into()));

    comments.add_custom("graph-diff", GraphDiff { bless: cx.args.bless });

    ui_test::run_tests_generic(
        vec![config],
        |path, config| {
            path.ends_with("Cargo.toml")
                .then(|| ui_test::default_any_file_filter(path, config))
        },
        |config, file_contents| {
            let mut path = file_contents.span().file;

            let per_test_output_path = config.out_dir.join(path.parent().unwrap()); // This `out_dir` has not been adapted specifically for our test (yet).
            let output_path = test_to_output_path(&per_test_output_path, &path, "callgraph");

            std::fs::create_dir_all(&per_test_output_path).unwrap();

            config
                .program
                .args
                .extend_from_slice(&["--output-path".into(), (&output_path).into()]);

            path.set_file_name("cga.toml");
            if std::fs::exists(&path).unwrap() {
                config
                    .program
                    .args
                    .extend_from_slice(&["--config-path".into(), (&path).into()]);
            }

            path.set_file_name("target-triple");
            if std::fs::exists(&path).unwrap() {
                config.target = Some(std::fs::read_to_string(path).unwrap());
            }
        },
        Box::new(WrappingStatusEmitter::text_diff(cx.into())),
    )
    .unwrap();
}

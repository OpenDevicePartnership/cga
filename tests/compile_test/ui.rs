use crate::compile_test::{TestContext, status_emitter::WrappingStatusEmitter};

pub(crate) fn run(cx: &TestContext) {
    let mut config = cx.base_config("ui", true);
    config.program.envs.push(("CGA_CONF_DIR".into(), Some("tests".into())));

    ui_test::run_tests_generic(
        vec![config],
        ui_test::default_file_filter,
        ui_test::default_per_file_config,
        Box::new(WrappingStatusEmitter::text_diff(cx.path_for_actual.clone())),
    )
    .unwrap();
}

//! A local name may also occur inside the typedef spelling in its declaration.
use super::*;

#[test]
fn typedef_named_local_can_be_edited_with_unknown_type_and_undo_controls() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let Edit::Local(mut local) = complete_internal(&app)
        .into_iter()
        .find(|e| matches!(e, Edit::Local(_)))
        .unwrap()
    else {
        unreachable!()
    };
    local.name = "pid".into();
    local.ty = "pid_t".into();
    run(&mut app, Edit::Local(local.clone()));
    let before = app.customize_form(app.revision(), &local.local).unwrap();
    assert_eq!(before.name, "pid");
    assert_eq!(before.ty, "pid_t");
    let c = app.function_c(app.revision(), &function).unwrap();
    assert!(
        c.lines.iter().any(|l| l
            .tokens
            .iter()
            .map(|t| t.text.as_str())
            .collect::<String>()
            .contains("pid_t pid;")),
        "{c:?}"
    );

    // Bare typedef names are retained as annotations even when unresolved. An
    // image structure must exist: use that existing refusal as the control.
    for ty in ["struct SyntheticUnknown", "pid_t", "int32_t"] {
        let revision = app.revision();
        local.name = "process_id".into();
        local.ty = ty.into();
        let mut edits = reasons(&app, &function, false);
        edits.push(Edit::Local(local.clone()));
        let result = submit(&mut app, &function, edits);
        if ty == "struct SyntheticUnknown" {
            let found = issues(result);
            assert!(
                found.iter().any(|i| i.why.contains("SyntheticUnknown")),
                "{found:?}"
            );
            assert_eq!(app.revision(), revision);
        } else {
            result.unwrap();
            let after = app.customize_form(app.revision(), &local.local).unwrap();
            assert_eq!(after.name, "process_id");
            assert_eq!(after.ty, ty);
            run(&mut app, Edit::Undo);
        }
        assert_eq!(
            app.customize_form(app.revision(), &local.local).unwrap(),
            before
        );
    }
}

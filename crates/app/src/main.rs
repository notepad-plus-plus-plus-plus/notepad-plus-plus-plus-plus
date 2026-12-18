use gpui_kit::{
    assets::Assets,
    component::input::{Editor, EditorState},
    *,
};

struct EditorWindow {
    editor: Entity<EditorState>,
}

impl Render for EditorWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(Editor::new(&self.editor))
    }
}

fn main() {
    gpui_kit::application().with_assets(Assets).run(|cx| {
        gpui_kit::init(cx);
        cx.activate(true);

        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let editor = cx.new(|cx| {
                EditorState::new(window, cx)
                    .line_number(true)
                    .soft_wrap(false)
            });
            cx.new(|_| EditorWindow { editor })
        })
        .detach_and_log_err(cx);
    });
}

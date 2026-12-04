slint::include_modules!();

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use i_slint_renderer_software::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::{
        Color, LogicalPosition, Window,
        platform::{Key, Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent},
    };
    use std::rc::Rc;

    struct Headless;

    impl Platform for Headless {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer))
        }
    }

    fn harness(touch: bool) -> UIKitHarness {
        slint::platform::set_platform(Box::new(Headless)).unwrap();
        let ui = UIKitHarness::new().unwrap();
        ui.set_touch(touch);
        ui.show().unwrap();
        ui.window()
            .dispatch_event(WindowEvent::WindowActiveChanged(true));
        ui
    }

    fn press(window: &Window, y: f32) {
        window.dispatch_event(WindowEvent::PointerPressed {
            position: LogicalPosition::new(20., y),
            button: PointerEventButton::Left,
        });
    }

    fn release(window: &Window, y: f32) {
        window.dispatch_event(WindowEvent::PointerReleased {
            position: LogicalPosition::new(20., y),
            button: PointerEventButton::Left,
        });
    }

    fn key(window: &Window, text: impl Into<slint::SharedString>) {
        let text = text.into();
        window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        window.dispatch_event(WindowEvent::KeyReleased { text });
    }

    #[test]
    fn size_variants_align_buttons_fields_and_toggles() {
        let ui = harness(false);
        for (size, desktop) in [
            (ControlSize::Xs, 32.),
            (ControlSize::Sm, 36.),
            (ControlSize::Md, 40.),
            (ControlSize::Lg, 44.),
            (ControlSize::Xl, 48.),
        ] {
            ui.set_size(size);
            for (touch, expected) in [(false, desktop), (true, 48.)] {
                ui.set_touch(touch);
                assert_eq!(
                    [
                        ui.get_button_height(),
                        ui.get_field_height(),
                        ui.get_toggle_height()
                    ],
                    [expected; 3],
                );
            }
        }
    }

    #[test]
    fn render_size_guide_at_desktop_and_phone_widths() {
        slint::platform::set_platform(Box::new(Headless)).unwrap();
        for (touch, theme, name) in [
            (false, ThemeChoice::Light, "desktop"),
            (true, ThemeChoice::Dark, "phone"),
        ] {
            let ui = GuideWindow::new().unwrap();
            ui.set_touch(touch);
            ui.global::<Theme>().invoke_apply(theme);
            ui.show().unwrap();
            let (w, h) = if touch { (320, 440) } else { (640, 400) };
            ui.window().set_size(slint::PhysicalSize::new(w, h));
            let shot = ui.window().take_snapshot().unwrap();
            assert_eq!(shot.width(), if touch { 320 } else { 640 });
            if let Some(dir) = std::env::var_os("ARX_UIKIT_SNAPSHOTS") {
                use std::io::Write;
                let path = std::path::PathBuf::from(dir).join(format!("{name}.ppm"));
                let mut out = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
                writeln!(out, "P6\n{} {}\n255", shot.width(), shot.height()).unwrap();
                for pixel in shot.as_slice() {
                    out.write_all(&[pixel.r, pixel.g, pixel.b]).unwrap();
                }
                out.flush().unwrap();
            }
        }
    }

    #[test]
    fn pointer_press_selection_and_disabled_state_use_the_touch_target() {
        let ui = harness(true);
        let window = ui.window();
        for height in [
            ui.get_button_height(),
            ui.get_toggle_height(),
            ui.get_field_height(),
        ] {
            assert!(height >= 48., "touch control is only {height}px tall");
        }
        assert!(ui.get_editor_height() >= 80.);

        press(window, 44.);
        assert!(ui.get_pressed());
        assert_eq!(ui.get_clicks(), 0);
        release(window, 44.);
        assert!(!ui.get_pressed());
        assert_eq!(ui.get_clicks(), 1);

        let toggle_y = ui.get_toggle_y() + 44.;
        press(window, toggle_y);
        release(window, toggle_y);
        assert!(ui.get_selected());
        assert_eq!(ui.get_toggles(), 1);

        ui.set_enabled(false);
        press(window, 44.);
        assert!(!ui.get_pressed());
        release(window, 44.);
        press(window, toggle_y);
        release(window, toggle_y);
        assert_eq!(ui.get_clicks(), 1);
        assert_eq!(ui.get_toggles(), 1);
        assert!(ui.get_selected());
    }

    #[test]
    fn tab_space_and_enter_operate_enabled_desktop_controls() {
        let ui = harness(false);
        let window = ui.window();
        assert_eq!(ui.get_button_height(), 32.);
        key(window, Key::Tab);
        assert!(ui.get_button_focused());

        key(window, Key::Return);
        assert_eq!(ui.get_clicks(), 1);
        key(window, Key::Tab);
        assert!(ui.get_toggle_focused());
        key(window, Key::Space);
        assert!(ui.get_selected());
        assert_eq!(ui.get_toggles(), 1);
        key(window, Key::Tab);
        assert!(ui.get_field_focused());

        ui.set_enabled(false);
        key(window, Key::Tab);
        assert!(ui.get_editor_focused());
        key(window, Key::Tab);
        assert!(ui.get_field_focused());
    }

    #[test]
    fn live_theme_and_model_echo_keep_focus_and_selection() {
        let ui = harness(false);
        let theme = ui.global::<Theme>();
        assert_eq!(theme.get_choice(), ThemeChoice::System);
        theme.invoke_apply(ThemeChoice::Light);
        assert!(!theme.get_dark());
        assert_eq!(theme.get_canvas(), Color::from_rgb_u8(255, 255, 255));
        let light_chrome = theme.get_chrome();

        let window = ui.window();
        let field_y = ui.get_field_y() + 16.;
        press(window, field_y);
        release(window, field_y);
        assert_eq!(ui.get_field_text(), "before");
        ui.invoke_select_field();
        theme.invoke_apply(ThemeChoice::Dark);
        assert!(theme.get_dark());
        assert_ne!(theme.get_chrome(), light_chrome);
        assert!(ui.get_field_focused());
        key(window, "a");
        assert_eq!(ui.get_field_text(), "a");

        ui.invoke_select_field();
        ui.set_field_model("a".into());
        slint::platform::update_timers_and_animations();
        key(window, "b");
        assert_eq!(ui.get_field_text(), "b");
        ui.set_field_model("remote".into());
        slint::platform::update_timers_and_animations();
        assert_eq!(ui.get_field_text(), "remote");
        assert!(ui.get_field_focused());

        ui.invoke_focus_and_select_editor();
        theme.invoke_apply(ThemeChoice::Slate);
        assert!(!theme.get_dark());
        assert_eq!(theme.get_canvas(), Color::from_rgb_u8(249, 249, 251));
        assert_ne!(theme.get_chrome(), light_chrome);
        assert!(ui.get_editor_focused());
        key(window, "c");
        assert_eq!(ui.get_editor_text(), "c");
        ui.set_editor_model("updated".into());
        slint::platform::update_timers_and_animations();
        assert_eq!(ui.get_editor_text(), "updated");
        assert!(ui.get_editor_focused());
        theme.invoke_apply(ThemeChoice::System);
        assert_eq!(theme.get_choice(), ThemeChoice::System);
    }
}

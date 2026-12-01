//! 键盘事件分类与 Alt+数字键识别。

use super::{Message, State};
use iced::keyboard::{
    self,
    key::{Code, Named, Physical},
    Key, Modifiers,
};
use iced::{window, Subscription};

pub(super) fn keyboard_events(state: &State) -> Subscription<Message> {
    // 正常运行时只订阅 Kite 自己使用的按键；否则外部截图、录屏和辅助工具的
    // 单键快捷键会先进入 Iced 窗口。录制快捷键时才临时接收完整按键流。
    if state.hotkey_recording {
        iced::event::listen_with(keyboard_message_recording)
    } else {
        iced::event::listen_with(keyboard_message_app)
            .with(state.files_mode && state.provider_mode.is_none() && !state.query.is_empty())
            .filter_map(file_mode_keyboard_message)
    }
}

pub(super) fn file_mode_keyboard_message(
    (editing_query, message): (bool, Message),
) -> Option<Message> {
    // Capture the input state before Iced processes this key. Deleting the last
    // character can publish QueryChanged("") before the app receives Backspace.
    if editing_query
        && matches!(
            message,
            Message::KeyPressed(Key::Named(Named::Backspace), ..)
        )
    {
        None
    } else {
        Some(message)
    }
}

fn keyboard_message_recording(
    event: iced::event::Event,
    status: iced_core::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    keyboard_message_with_status(event, true, status)
}

fn keyboard_message_app(
    event: iced::event::Event,
    status: iced_core::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    keyboard_message_with_status(event, false, status)
}

fn keyboard_message_with_status(
    event: iced::event::Event,
    recording: bool,
    status: iced_core::event::Status,
) -> Option<Message> {
    if !recording
        && matches!(
            &event,
            iced::event::Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Backspace),
                repeat: true,
                ..
            })
        )
    {
        // Holding Backspace still edits text in the widget; mode cancellation
        // requires two distinct presses.
        return None;
    }
    if should_route_event(&event, status) {
        keyboard_message(event, recording)
    } else {
        None
    }
}

fn should_route_event(event: &iced::event::Event, status: iced_core::event::Status) -> bool {
    // `iced::event::listen()` only exposes events that no widget captured.
    // Horizontal arrows are captured by text_input for caret movement, but
    // the launcher must also receive them so its navigation mode can decide
    // between caret movement and result-grid movement.
    matches!(
        event,
        iced::event::Event::Keyboard(_) | iced::event::Event::InputMethod(_)
    ) || status == iced_core::event::Status::Ignored
}

fn keyboard_message(event: iced::event::Event, recording: bool) -> Option<Message> {
    match event {
        iced::event::Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            ..
        }) if recording || app_key(&key, physical_key, modifiers) => {
            Some(Message::KeyPressed(key, physical_key, modifiers))
        }
        iced::event::Event::Keyboard(keyboard::Event::KeyReleased { key, modifiers, .. })
            if recording || matches!(key, Key::Named(Named::Alt)) =>
        {
            Some(Message::KeyReleased(key, modifiers))
        }
        iced::event::Event::InputMethod(im) => match im {
            iced_core::input_method::Event::Opened => Some(Message::Composing(true)),
            iced_core::input_method::Event::Preedit(s, _) => {
                Some(Message::Composing(!s.is_empty()))
            }
            iced_core::input_method::Event::Commit(s) => Some(Message::ImeCommit(s)),
            iced_core::input_method::Event::Closed => Some(Message::Composing(false)),
        },
        iced::event::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Message::CursorMoved(position))
        }
        iced::event::Event::Window(window::Event::Unfocused) => Some(Message::WindowBlur),
        iced::event::Event::Mouse(iced::mouse::Event::ButtonPressed(btn)) => {
            Some(Message::MousePressed(btn))
        }
        _ => None,
    }
}

fn app_key(key: &Key, physical: Physical, mods: Modifiers) -> bool {
    match key {
        Key::Named(
            Named::Escape
            | Named::ArrowUp
            | Named::ArrowDown
            | Named::ArrowLeft
            | Named::ArrowRight
            | Named::Enter
            | Named::F10
            | Named::Alt
            | Named::Backspace,
        ) => true,
        Key::Character(c) => {
            // 字符路径：带 Alt 的数字，或任意字符（后续再判，避免 SYSKEY 下 modifiers 丢 Alt）
            let _ = c;
            true
        }
        _ => {
            // 物理数字键（含小键盘）：无 Alt 也放行，由 on_key 用本地 alt_down / modifiers 判定
            physical_digit_code(physical).is_some() || mods.alt()
        }
    }
}

fn physical_digit_code(physical: Physical) -> Option<u32> {
    let code = match physical {
        Physical::Code(code) => code,
        Physical::Unidentified(_) => return None,
    };
    match code {
        Code::Digit1 | Code::Numpad1 => Some(1),
        Code::Digit2 | Code::Numpad2 => Some(2),
        Code::Digit3 | Code::Numpad3 => Some(3),
        Code::Digit4 | Code::Numpad4 => Some(4),
        Code::Digit5 | Code::Numpad5 => Some(5),
        Code::Digit6 | Code::Numpad6 => Some(6),
        Code::Digit7 | Code::Numpad7 => Some(7),
        Code::Digit8 | Code::Numpad8 => Some(8),
        Code::Digit9 | Code::Numpad9 => Some(9),
        _ => None,
    }
}

/// Alt+1..9 → 结果下标。
/// 兼容：iced modifiers.alt()、本地跟踪的 Alt 按下态、逻辑字符、物理 Digit/Numpad。
pub(super) fn alt_digit_index(
    key: &Key,
    physical: Physical,
    mods: Modifiers,
    alt_down: bool,
) -> Option<usize> {
    if !mods.alt() && !alt_down {
        return None;
    }
    let from_char = |c: &str| {
        c.chars()
            .next()
            .and_then(|ch| ch.to_digit(10))
            .filter(|d| *d >= 1)
            .map(|d| (d - 1) as usize)
    };
    if let Key::Character(c) = key {
        if let Some(i) = from_char(c) {
            return Some(i);
        }
    }
    physical_digit_code(physical).map(|d| (d - 1) as usize)
}

/// 某些 Windows 输入链路只向 text_input 报告 Alt+数字后的文本变化，
/// 不向应用订阅交付数字 KeyPressed。只接受在按下 Alt 时 Query 后追加的单个 1..9。
pub(super) fn alt_digit_from_query_change(before: &str, after: &str) -> Option<usize> {
    let appended = after.strip_prefix(before)?;
    if appended.len() != 1 {
        return None;
    }
    appended
        .chars()
        .next()
        .and_then(|c| c.to_digit(10))
        .filter(|d| (1..=9).contains(d))
        .map(|d| (d - 1) as usize)
}

#[cfg(test)]
mod alt_digit_tests {
    use super::super::test_support::test_state;
    use super::super::*;
    use super::*;
    use iced::keyboard::Modifiers;

    #[test]
    fn alt_digit_text_input_without_digit_key_event_launches_result() {
        for (before, after) in [("", "1"), ("k", "k1")] {
            let mut state = test_state(before);
            let _ = update(
                &mut state,
                Message::KeyPressed(
                    Key::Named(Named::Alt),
                    Physical::Code(Code::KeyA),
                    Modifiers::empty(),
                ),
            );
            let _ = update(&mut state, Message::QueryChanged(after.into()));
            assert!(
                state.settings_open,
                "Alt+1 should open the first result from {before:?}"
            );
            assert_eq!(state.query, before, "Alt+1 must not change the query");
        }
    }

    #[test]
    fn alt_digit_key_event_then_text_input_does_not_change_opened_result_or_query() {
        let mut state = test_state("k");
        let _ = update(
            &mut state,
            Message::KeyPressed(
                Key::Named(Named::Alt),
                Physical::Code(Code::KeyA),
                Modifiers::empty(),
            ),
        );
        let _ = update(
            &mut state,
            Message::KeyPressed(
                Key::Unidentified,
                Physical::Code(Code::Digit1),
                Modifiers::ALT,
            ),
        );
        assert!(state.settings_open);
        let _ = update(&mut state, Message::QueryChanged("k1".into()));
        assert_eq!(state.query, "k");
        assert_eq!(state.selected, 0);
    }

    #[test]
    fn ordinary_number_input_remains_search_text() {
        let mut state = test_state("k");
        let _ = update(&mut state, Message::QueryChanged("k1".into()));
        assert_eq!(state.query, "k1");
        assert!(!state.settings_open);
    }

    #[test]
    fn alt_digit_outside_results_does_not_launch_or_modify_query() {
        let mut state = test_state("k");
        let _ = update(
            &mut state,
            Message::KeyPressed(
                Key::Named(Named::Alt),
                Physical::Code(Code::KeyA),
                Modifiers::empty(),
            ),
        );
        let _ = update(&mut state, Message::QueryChanged("k2".into()));
        assert_eq!(state.query, "k");
        assert!(!state.settings_open);
    }

    #[test]
    fn physical_digit_with_alt_maps_to_index() {
        let mods = Modifiers::ALT;
        let key = Key::Unidentified;
        assert_eq!(
            alt_digit_index(&key, Physical::Code(Code::Digit1), mods, false),
            Some(0)
        );
        assert_eq!(
            alt_digit_index(&key, Physical::Code(Code::Numpad9), mods, false),
            Some(8)
        );
        assert_eq!(
            alt_digit_index(&key, Physical::Code(Code::Digit0), mods, false),
            None
        );
    }

    #[test]
    fn character_digit_still_works() {
        let mods = Modifiers::ALT;
        let key: Key = Key::Character("3".into());
        assert_eq!(
            alt_digit_index(&key, Physical::Code(Code::KeyC), mods, false),
            Some(2)
        );
    }

    #[test]
    fn local_alt_down_without_modifiers_flag() {
        // SYSKEY：modifiers 可能没有 ALT，但本地跟踪到 Alt 按下
        let mods = Modifiers::empty();
        let key = Key::Unidentified;
        assert_eq!(
            alt_digit_index(&key, Physical::Code(Code::Digit2), mods, true),
            Some(1)
        );
    }

    #[test]
    fn without_alt_is_none() {
        let mods = Modifiers::empty();
        let key: Key = Key::Character("1".into());
        assert_eq!(
            alt_digit_index(&key, Physical::Code(Code::Digit1), mods, false),
            None
        );
    }

    #[test]
    fn captured_keyboard_events_are_routed_to_app() {
        let event = iced::event::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: Key::Named(Named::ArrowLeft),
            modified_key: Key::Named(Named::ArrowLeft),
            physical_key: Physical::Code(Code::ArrowLeft),
            location: iced::keyboard::Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: false,
        });

        assert!(
            should_route_event(&event, iced_core::event::Status::Captured),
            "text_input captures ArrowLeft/ArrowRight, but the launcher still needs the event to apply its navigation-mode rule"
        );
        assert!(matches!(
            keyboard_message_with_status(event, false, iced_core::event::Status::Captured,),
            Some(Message::KeyPressed(Key::Named(Named::ArrowLeft), ..))
        ));
    }

    #[test]
    fn holding_backspace_does_not_count_as_two_presses() {
        let mut state = test_state("");
        state.files_mode = true;
        let event = |repeat| {
            iced::event::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: Key::Named(Named::Backspace),
                modified_key: Key::Named(Named::Backspace),
                physical_key: Physical::Code(Code::Backspace),
                location: iced::keyboard::Location::Standard,
                modifiers: Modifiers::empty(),
                text: None,
                repeat,
            })
        };
        let first =
            keyboard_message_with_status(event(false), false, iced_core::event::Status::Captured)
                .unwrap();
        let _ = update(&mut state, first);
        for _ in 0..10 {
            assert!(keyboard_message_with_status(
                event(true),
                false,
                iced_core::event::Status::Captured
            )
            .is_none());
        }
        assert!(state.files_mode);
        let second =
            keyboard_message_with_status(event(false), false, iced_core::event::Status::Captured)
                .unwrap();
        let _ = update(&mut state, second);
        assert!(!state.files_mode);
        assert!(
            keyboard_message_with_status(event(true), true, iced_core::event::Status::Captured)
                .is_some(),
            "录制快捷键时保留完整事件"
        );
    }
}

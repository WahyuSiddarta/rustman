use iced::{
    Alignment, Background, Border, Color, Element, Length,
    widget::{Space, TextInput, column, container, row, text, text_input},
};

use crate::{
    message::{Message, RequestMsg},
    state::tabs::{RequestTabState, WsFrame, WsMessage},
    ui::{
        components::{
            button::{Size, Variant, button, button_with_icon},
            field, hairline, scroll, status_dot,
        },
        icons,
        theme::{
            CONTROL_LG, LINE_MD, MONO, Palette, SPACE_LG, SPACE_MD, SPACE_XS, TEXT_CAPTION,
            TEXT_MD, TEXT_SM, Tokens, UI_FONT, line,
        },
    },
};

/// Messages the feed draws, newest last: a widget each, every frame, so
/// the rest of the kept history waits off screen.
const FEED_SHOWN: usize = 200;

pub fn view(tab: &RequestTabState) -> Element<'_, Message> {
    let ws = &tab.ws;

    let t = Palette::tokens();
    let (status, color) = if ws.connected {
        ("Connected", t.status.success)
    } else if ws.connecting {
        ("Connecting…", t.accent_text)
    } else {
        ("Disconnected", t.text_muted)
    };
    let mut controls = column![status_dot::status_text(status, color)].spacing(SPACE_MD);
    if tab.is_mqtt() {
        let editable = !ws.connected && !ws.connecting;
        let username = input(t, "Username (optional)", &ws.username)
            .on_input_maybe(editable.then_some(|v| Message::Request(RequestMsg::MqttUsername(v))));
        let password = input(t, "Password", &ws.password)
            .secure(true)
            .on_input_maybe(editable.then_some(|v| Message::Request(RequestMsg::MqttPassword(v))));
        let topic = input(t, "Topic or subscription filter", &ws.topic)
            .on_input(|v| Message::Request(RequestMsg::MqttTopic(v)));
        let subscription = |label: &'static str, subscribe, variant| {
            button(t, label, variant, Size::Large).on_press_maybe(
                (ws.connected && !ws.topic.is_empty())
                    .then_some(Message::Request(RequestMsg::MqttSubscribe(subscribe))),
            )
        };
        controls = controls
            .push(row![username, password].spacing(SPACE_MD))
            .push(
                row![
                    topic,
                    subscription("Subscribe", true, Variant::Secondary),
                    subscription("Unsubscribe", false, Variant::Ghost)
                ]
                .spacing(SPACE_MD)
                .align_y(Alignment::Center),
            );
    }

    let mut feed = column![].spacing(SPACE_XS).padding([SPACE_MD, SPACE_LG]);
    let hidden = ws.messages.len().saturating_sub(FEED_SHOWN);
    if hidden > 0 {
        feed = feed.push(
            text(format!("{hidden} earlier messages not shown"))
                .size(TEXT_CAPTION)
                .color(Palette::text_subtle()),
        );
    }
    for msg in ws.messages.newest(FEED_SHOWN) {
        feed = feed.push(message_bubble(msg));
    }
    let messages: Element<'_, Message> = if ws.messages.is_empty() {
        let hint = if ws.connecting {
            "Waiting for the connection…"
        } else if ws.connected && tab.is_mqtt() {
            "Subscribe to a topic or publish a message."
        } else if ws.connected {
            "Send a message to start the feed."
        } else {
            "Connect to start messaging."
        };
        container(text(hint).size(TEXT_SM).color(t.text_muted))
            .center(Length::Fill)
            .into()
    } else {
        scroll::vertical(t, feed).height(Length::Fill).into()
    };

    let action = Message::Request(RequestMsg::WsSend);
    let composer = row![
        input(t, "Message to send…", &ws.draft)
            .on_input(|s| Message::Request(RequestMsg::WsMessageChanged(s)))
            .on_submit_maybe(ws.connected.then_some(action.clone())),
        button_with_icon(
            t,
            icons::send(),
            if tab.is_mqtt() { "Publish" } else { "Send" },
            Variant::Primary,
            Size::Large
        )
        .on_press_maybe(ws.connected.then_some(action)),
    ]
    .spacing(SPACE_MD)
    .align_y(Alignment::Center)
    .padding([SPACE_MD, SPACE_LG]);

    column![
        controls.padding([SPACE_MD, SPACE_LG]),
        hairline(t),
        messages,
        hairline(t),
        composer
    ]
    .into()
}

fn input<'a>(t: &'a Tokens, placeholder: &'a str, value: &'a str) -> TextInput<'a, Message> {
    text_input(placeholder, value)
        .font(UI_FONT)
        .size(TEXT_MD)
        .line_height(line(LINE_MD))
        .padding([(CONTROL_LG - LINE_MD) / 2.0, SPACE_LG])
        .style(move |_, status| field::field(t, status))
}

/// Chat-style bubble: outgoing on the right in accent, incoming on the left.
fn message_bubble(msg: &WsMessage) -> Element<'_, Message> {
    let (bg, border_color, label, label_color) = if msg.frame == WsFrame::Sent {
        (
            Palette::accent_soft(),
            Color {
                a: 0.3,
                ..Palette::accent()
            },
            "→ sent",
            Palette::accent(),
        )
    } else {
        (
            Palette::surface_high(),
            Palette::border_subtle(),
            "← recv",
            Palette::success(),
        )
    };

    let bubble = container(
        column![
            text(label)
                .size(crate::ui::theme::TEXT_CAPTION)
                .color(label_color),
            text(msg.text.as_str())
                .size(12)
                .color(if msg.frame == WsFrame::Binary {
                    Palette::text_muted()
                } else {
                    Palette::text()
                })
                .font(MONO),
        ]
        .spacing(2),
    )
    .padding([6, 10])
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    })
    .max_width(560);

    let aligned: Element<Message> = if msg.frame == WsFrame::Sent {
        row![Space::new().width(Length::Fill), bubble].into()
    } else {
        row![bubble, Space::new().width(Length::Fill)].into()
    };
    container(aligned).width(Length::Fill).into()
}

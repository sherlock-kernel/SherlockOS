//! Phone Link (ADR 0078): the texts of `sherlockos-phone`'s notifications, of « Téléphone » and
//! of Control Room's « Téléphone » page. See `docs/phone.md`.

use crate::i18n::Tr;

/// The application named by a message's notification.
pub const MESSAGES: Tr = Tr("phone-messages");
/// The button of a message's notification, which opens its conversation.
pub const REPLY: Tr = Tr("phone-reply");
/// A message without a number.
pub const UNKNOWN: Tr = Tr("phone-unknown");
/// The application named by a call's notification.
pub const PHONE: Tr = Tr("phone-app");
/// A ringing call's notification.
pub const INCOMING_CALL: Tr = Tr("phone-incoming-call");
/// Its buttons.
pub const ANSWER: Tr = Tr("phone-answer");
pub const DECLINE: Tr = Tr("phone-decline");
/// A call without a number.
pub const HIDDEN_NUMBER: Tr = Tr("phone-hidden-number");

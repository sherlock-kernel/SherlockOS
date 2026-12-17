//! The Sherlock page (lot A-22): where Sherlock shows itself (`sherlock.conf`, lot A-24c: its
//! panel, its companion, its head in the bar, each on or off), which of its watchers alert,
//! and from which thresholds (`alerts.conf`, read by `sherlockd --watch` at each round).

use iced::Element;
use sherlock_ui::component as ui;
use sherlock_ui::control_room::{self as cr, texts as t};

use crate::app::{Alert, App, Change as SettingChange, Message, Percent, Presence, percents};
use crate::mcp::{Change as McpChange, Check};
use crate::memory::Change;
use crate::search::Setting;
use crate::settings::File;

impl App {
    pub(crate) fn sherlock(&self, width: f32) -> Vec<Element<'_, Message>> {
        let config = self.settings.alerts;
        let switch = |on: bool, change: fn(bool) -> Message| -> Element<'_, Message> {
            ui::toggle(on, self.enabled(File::Alerts, change)).into()
        };
        let menu = |offered: &[u8], current: u8, on: bool, change: fn(Percent) -> Alert| match self
            .can_change(File::Alerts)
            && on
        {
            true => ui::dropdown(
                percents(offered, current),
                Some(Percent(current)),
                move |p| Message::Set(SettingChange::Alert(change(p))),
                cr::DELAY_WIDTH,
            ),
            false => ui::description(Percent(current).to_string()).into(),
        };
        let rows = vec![
            self.row(
                Setting::AlertDisk,
                width,
                t::ALERT_DISK_HELP.get(),
                switch(config.disk, |on| {
                    Message::Set(SettingChange::Alert(Alert::Disk(on)))
                }),
                false,
            ),
            self.row(
                Setting::AlertDiskPercent,
                width,
                t::ALERT_DISK_PERCENT_HELP.get(),
                menu(
                    &cr::ALERT_DISK_PERCENTS,
                    config.disk_percent,
                    config.disk,
                    Alert::DiskPercent,
                ),
                false,
            ),
            self.row(
                Setting::AlertUnits,
                width,
                t::ALERT_UNITS_HELP.get(),
                switch(config.units, |on| {
                    Message::Set(SettingChange::Alert(Alert::Units(on)))
                }),
                false,
            ),
            self.row(
                Setting::AlertBattery,
                width,
                t::ALERT_BATTERY_HELP.get(),
                switch(config.battery, |on| {
                    Message::Set(SettingChange::Alert(Alert::Battery(on)))
                }),
                false,
            ),
            self.row(
                Setting::AlertBatteryPercent,
                width,
                t::ALERT_BATTERY_PERCENT_HELP.get(),
                menu(
                    &cr::ALERT_BATTERY_PERCENTS,
                    config.battery_percent,
                    config.battery,
                    Alert::BatteryPercent,
                ),
                false,
            ),
            self.row(
                Setting::AlertUpdates,
                width,
                t::ALERT_UPDATES_HELP.get(),
                switch(config.updates, |on| {
                    Message::Set(SettingChange::Alert(Alert::Updates(on)))
                }),
                false,
            ),
        ];
        vec![
            self.presences_card(width),
            self.card(Some(t::ALERTS.get()), rows),
            self.memory_card(),
            self.mcp_card(),
            self.allowed_card(),
        ]
    }

    /// « Présences » (lot A-24c): Sherlock in its panel, the companion, the head in the bar; and
    /// his outfit by the date (lot M-02).
    fn presences_card(&self, width: f32) -> Element<'_, Message> {
        let config = self.settings.sherlock;
        let switch = |on: bool, change: fn(bool) -> Message| -> Element<'_, Message> {
            ui::toggle(on, self.enabled(File::Sherlock, change)).into()
        };
        let rows = vec![
            self.row(
                Setting::PresencePanel,
                width,
                t::PRESENCE_PANEL_HELP.get(),
                switch(config.panel, |on| {
                    Message::Set(SettingChange::Presence(Presence::Panel(on)))
                }),
                false,
            ),
            self.row(
                Setting::PresenceCompanion,
                width,
                t::PRESENCE_COMPANION_HELP.get(),
                switch(config.companion, |on| {
                    Message::Set(SettingChange::Presence(Presence::Companion(on)))
                }),
                false,
            ),
            self.row(
                Setting::PresenceBar,
                width,
                t::PRESENCE_BAR_HELP.get(),
                switch(config.bar, |on| {
                    Message::Set(SettingChange::Presence(Presence::Bar(on)))
                }),
                false,
            ),
            self.row(
                Setting::PresenceSeasons,
                width,
                t::PRESENCE_SEASONS_HELP.get(),
                switch(config.seasons, |on| {
                    Message::Set(SettingChange::Presence(Presence::Seasons(on)))
                }),
                false,
            ),
        ];
        self.card(Some(t::PRESENCES.get()), rows)
    }

    /// « Mémoire » (lot A-23b): each fact, changed in place or forgotten, then « Tout oublier »,
    /// pressed twice.
    fn memory_card(&self) -> Element<'_, Message> {
        use iced::widget::{row, space, text};
        use iced::{Alignment, Length};
        use sherlock_ui::metrics;
        let memory = &self.memory;
        let mut rows: Vec<Element<'_, Message>> = vec![ui::description(t::MEMORY_ABOUT).into()];
        match &memory.facts {
            None => rows.push(ui::description(t::MEMORY_LOADING).into()),
            Some(facts) if facts.is_empty() => {
                rows.push(ui::body(t::MEMORY_EMPTY).into());
            }
            Some(facts) => {
                for (index, fact) in facts.iter().enumerate() {
                    rows.push(ui::divider());
                    let line: Element<'_, Message> = match &memory.editing {
                        Some((editing, value)) if *editing == index => {
                            let field = ui::text_field(
                                t::MEMORY.get(),
                                value,
                                Some(|s| memory_change(Change::Text(s))),
                            )
                            .on_submit(memory_change(Change::Save))
                            .width(Length::Fill);
                            row![
                                field,
                                ui::secondary_button(
                                    t::CANCEL.get(),
                                    Some(memory_change(Change::Cancel))
                                ),
                                ui::primary_button(
                                    t::MEMORY_SAVE.get(),
                                    Some(memory_change(Change::Save))
                                ),
                            ]
                            .spacing(metrics::GAP_ICON)
                            .align_y(Alignment::Center)
                            .into()
                        }
                        _ => row![
                            ui::body(fact.as_str()).width(Length::Fill),
                            ui::secondary_button(
                                t::MEMORY_EDIT.get(),
                                Some(memory_change(Change::Edit(index)))
                            ),
                            ui::secondary_button(
                                t::MEMORY_FORGET.get(),
                                Some(memory_change(Change::Forget(index)))
                            ),
                        ]
                        .spacing(metrics::GAP_ICON)
                        .align_y(Alignment::Center)
                        .into(),
                    };
                    rows.push(line);
                }
                rows.push(ui::divider());
                let label = if memory.confirm {
                    t::MEMORY_FORGET_ALL_SURE
                } else {
                    t::MEMORY_FORGET_ALL
                };
                let forget_all =
                    ui::danger_button(label.get(), Some(memory_change(Change::ForgetAll)));
                rows.push(row![space::horizontal(), forget_all].into());
            }
        }
        if let Some(problem) = memory.problem {
            rows.push(
                text(problem)
                    .size(sherlock_ui::typography::small_size())
                    .style(sherlock_ui::panels::error_text)
                    .into(),
            );
        }
        self.card(Some(t::MEMORY.get()), rows)
    }
}

impl App {
    /// « Toujours autorisées » (lot A-59): each action Sherlock runs without asking, by its
    /// tool's name, taken back with « Retirer ».
    fn allowed_card(&self) -> Element<'_, Message> {
        use iced::widget::{row, text};
        use iced::{Alignment, Length};
        use sherlock_ui::{metrics, typography};
        let card = &self.allowed;
        let mut rows: Vec<Element<'_, Message>> = vec![ui::description(t::ALLOWED_ABOUT).into()];
        match &card.tools {
            None => {}
            Some(tools) if tools.is_empty() => rows.push(ui::body(t::ALLOWED_EMPTY).into()),
            Some(tools) => {
                for tool in tools {
                    rows.push(ui::divider());
                    let words = ui::body(tool.as_str()).width(Length::Fill);
                    let revoke = ui::secondary_button(
                        t::ALLOWED_REVOKE.get(),
                        Some(Message::Allowed(crate::allowed::Change::Revoke(
                            tool.clone(),
                        ))),
                    );
                    rows.push(
                        row![words, revoke]
                            .spacing(metrics::GAP_ICON)
                            .align_y(Alignment::Center)
                            .into(),
                    );
                }
            }
        }
        if card.problem {
            rows.push(
                text(t::ALLOWED_PROBLEM.get())
                    .size(typography::small_size())
                    .style(sherlock_ui::panels::error_text)
                    .into(),
            );
        }
        self.card(Some(t::ALLOWED.get()), rows)
    }

    /// « Serveurs MCP » (lot A-44, ADR 0070): the user's servers, each switched, checked, its
    /// tools switched one by one and its log read; a form to add one; Claude Desktop's servers
    /// imported; the file opened.
    fn mcp_card(&self) -> Element<'_, Message> {
        use iced::widget::{column, row, space, text};
        use iced::{Alignment, Length};
        use sherlock_ui::{metrics, typography};
        let card = &self.mcp;
        let error = |words: String| -> Element<'_, Message> {
            text(words)
                .size(typography::small_size())
                .style(sherlock_ui::panels::error_text)
                .into()
        };
        let mut rows: Vec<Element<'_, Message>> = vec![
            column![ui::description(t::MCP_ABOUT), ui::description(t::MCP_OURS)]
                .spacing(metrics::GAP_ICON / 2.0)
                .into(),
        ];
        match &card.file {
            None => rows.push(ui::description(t::MCP_LOADING).into()),
            Some(Err(why)) => rows.push(error(t::mcp_unreadable(why))),
            Some(Ok(file)) => {
                let entries = file.entries();
                if entries.is_empty() && card.form.is_none() {
                    rows.push(ui::body(t::MCP_EMPTY).into());
                }
                for entry in entries {
                    rows.push(self.mcp_row(entry));
                }
            }
        }
        if let Some(form) = &card.form {
            rows.push(mcp_form(form));
        }
        if let Some(notice) = &card.notice {
            rows.push(ui::description(notice.clone()).into());
        }
        let import = card
            .claude_desktop
            .is_some()
            .then_some(mcp_change(McpChange::Import));
        let add = card.form.is_none().then_some(mcp_change(McpChange::Add));
        rows.push(
            row![
                ui::secondary_button(t::MCP_IMPORT.get(), import),
                ui::secondary_button(
                    t::MCP_OPEN_FILE.get(),
                    card.path
                        .is_some()
                        .then_some(mcp_change(McpChange::OpenFile))
                ),
                space::horizontal(),
                ui::primary_button(t::MCP_ADD.get(), add),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into(),
        );
        self.card(Some(t::MCP.get()), rows)
    }

    /// A server of the file: its name, its line, its buttons and its switch; its tools and its
    /// log under it while it is open.
    fn mcp_row(&self, entry: sherlock_mcp::Entry) -> Element<'_, Message> {
        use iced::widget::{column, row, text};
        use iced::{Alignment, Length};
        use sherlock_ui::{color, metrics, typography};
        let card = &self.mcp;
        let name = entry.name.clone();
        let line = card.line(&name, &entry.server);
        let words = column![
            ui::body(name.clone()).font(typography::ui_semibold()),
            ui::ellipsis(line)
                .size(typography::small_size())
                .color(color::palette().text_secondary)
                .width(Length::Fill),
        ]
        .width(Length::Fill);
        let mut line = row![words]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
        let check = card.checks.get(&name);
        let runs_by_command = entry
            .server
            .as_ref()
            .is_ok_and(|s| matches!(s.transport, sherlock_mcp::Transport::Command { .. }));
        if runs_by_command {
            let checking = matches!(check, Some(Check::Running));
            line = line.push(ui::secondary_button(
                t::MCP_CHECK.get(),
                (!checking).then(|| mcp_change(McpChange::Check(name.clone()))),
            ));
            if matches!(check, Some(Check::Done(..))) {
                let open = card.open.as_deref() == Some(name.as_str());
                let label = if open {
                    t::MCP_TOOLS_HIDE
                } else {
                    t::MCP_TOOLS_SHOW
                };
                line = line.push(ui::secondary_button(
                    label.get(),
                    Some(mcp_change(McpChange::Open(name.clone()))),
                ));
            }
        }
        let sure = card.removing.as_deref() == Some(name.as_str());
        let remove = if sure {
            t::MCP_REMOVE_SURE
        } else {
            t::MCP_REMOVE
        };
        line = line.push(ui::danger_button(
            remove.get(),
            Some(mcp_change(McpChange::Remove(name.clone()))),
        ));
        let server = entry.server.as_ref().ok();
        if let Some(server) = server {
            let on = !server.disabled;
            line = line.push(ui::toggle_to(
                on,
                Some(mcp_change(McpChange::Switch(name.clone(), !on))),
            ));
        }
        let line = iced::widget::container(line).padding([metrics::GAP_ICON / 2.0, 0.0]);
        let (Some(server), Some(Check::Done(tools, _)), true) =
            (server, check, card.open.as_deref() == Some(name.as_str()))
        else {
            return line.into();
        };
        // Its tools, each on its switch, then what it wrote.
        let mut under = column![].spacing(metrics::GAP_ICON);
        if tools.is_empty() {
            under = under.push(ui::description(t::MCP_TOOLS_EMPTY));
        }
        for (tool, description) in tools {
            let offered = server.offers(tool);
            let words = column![
                ui::body(tool.clone()).font(typography::code()),
                ui::ellipsis(description.clone())
                    .size(typography::small_size())
                    .color(color::palette().text_secondary)
                    .width(Length::Fill),
            ]
            .width(Length::Fill);
            let switch = ui::toggle_to(
                offered,
                Some(mcp_change(McpChange::Tool(
                    name.clone(),
                    tool.clone(),
                    !offered,
                ))),
            );
            under = under.push(
                row![words, switch]
                    .spacing(metrics::GAP_ICON)
                    .align_y(Alignment::Center),
            );
        }
        under = under.push(ui::description(t::MCP_LOG));
        let log = match card.log.as_deref() {
            Some(log) if !log.trim().is_empty() => log.to_owned(),
            Some(_) => t::MCP_LOG_EMPTY.get().to_owned(),
            None => String::new(),
        };
        under = under.push(
            text(log)
                .font(typography::code())
                .size(typography::code_small_size())
                .color(color::palette().text_secondary),
        );
        column![
            line,
            iced::widget::container(under)
                .padding(iced::Padding::ZERO.left(metrics::GAP_ICON * 2.0))
        ]
        .spacing(metrics::GAP_ICON)
        .into()
    }
}

/// « Ajouter un serveur »: its name, its command line and its variables, or its address and
/// its token (lot A-57).
fn mcp_form(form: &crate::mcp::Form) -> Element<'_, Message> {
    use iced::widget::{column, row, space, text, text as label};
    use iced::{Alignment, Length};
    use sherlock_ui::{metrics, typography};
    let field =
        |name: &'static str, value: &str, placeholder: &str, change: fn(String) -> Message| {
            row![
                label(name)
                    .font(typography::ui())
                    .size(typography::ui_size())
                    .width(Length::Fixed(FORM_LABEL)),
                ui::text_field(placeholder, value, Some(change)).width(Length::Fill),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
        };
    let mut form_rows = column![
        field(t::MCP_NAME.get(), &form.name, "github", |s| {
            mcp_change(McpChange::Name(s))
        }),
        field(
            t::MCP_COMMAND.get(),
            &form.command,
            "npx -y @modelcontextprotocol/server-github",
            |s| mcp_change(McpChange::Command(s))
        ),
    ]
    .spacing(metrics::GAP_ICON);
    // A server at an address takes a token, kept in the keyring; a command, its variables.
    form_rows = if form.address() {
        form_rows.push(
            row![
                label(t::MCP_TOKEN.get())
                    .font(typography::ui())
                    .size(typography::ui_size())
                    .width(Length::Fixed(FORM_LABEL)),
                ui::text_field(
                    t::MCP_TOKEN_PLACEHOLDER.get(),
                    &form.token,
                    Some(|s| mcp_change(McpChange::Token(s)))
                )
                .secure(true)
                .width(Length::Fill),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center),
        )
    } else {
        form_rows.push(field(
            t::MCP_ENV.get(),
            &form.env,
            t::MCP_ENV_PLACEHOLDER.get(),
            |s| mcp_change(McpChange::Env(s)),
        ))
    };
    if let Some(problem) = form.problem {
        form_rows = form_rows.push(
            text(problem)
                .size(typography::small_size())
                .style(sherlock_ui::panels::error_text),
        );
    }
    form_rows
        .push(
            row![
                space::horizontal(),
                ui::secondary_button(t::CANCEL.get(), Some(mcp_change(McpChange::Cancel))),
                ui::primary_button(t::MCP_SAVE.get(), Some(mcp_change(McpChange::Save))),
            ]
            .spacing(metrics::GAP_ICON),
        )
        .into()
}

/// The width of the form's labels.
const FORM_LABEL: f32 = 96.0;

fn mcp_change(change: McpChange) -> Message {
    Message::Mcp(change)
}

fn memory_change(change: Change) -> Message {
    Message::Memory(change)
}

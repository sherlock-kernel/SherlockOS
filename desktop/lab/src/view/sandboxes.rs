//! « Bacs à sable » (lot L-18): what the engine offers (a microVM, a container said as such, or
//! why not), the form of a new sandbox (the presets, the name, the folder or the file, the
//! advanced panel), then one card per sandbox: its state, isolation, network, CPU and memory
//! live, its ports with « Ouvrir dans le navigateur », its actions; its snapshots as a timeline.

use iced::widget::{Column, Row, Space, column, container, row, space};
use iced::{Alignment, Element, Length};
use sandbox_engine::spec::{PRESETS, Preset};
use sandbox_engine::{Isolation, Readiness, Sandbox, Snapshot, State, Step};
use sherlock_ui::component as ui;
use sherlock_ui::i18n::Tr;
use sherlock_ui::lab::{self as look, text as t};
use sherlock_ui::{color, metrics, theme, typography};

use super::containers::state_line;
use crate::app::sandboxes::{CPUS, DISKS, MEMORIES};
use crate::app::{Act, App, Bac, Form, Gib, Message, Mib, NetworkChoice, Sandboxes};

fn bac(message: Bac) -> Message {
    Message::Sandbox(message)
}

impl App {
    /// The engine's state, the form, then the sandboxes, scrolled together.
    pub(super) fn sandboxes_section(&self) -> Element<'_, Message> {
        let s = &self.sandboxes;
        let p = color::palette();
        let mut content = Column::new().spacing(look::PAGE_GAP);
        match s.readiness {
            None => return ui::busy_line(t::SBX_READING.get()),
            Some(Readiness::Ready(Isolation::MicroVm)) => {}
            Some(Readiness::Ready(Isolation::Container(fallback))) => {
                // What to do for a real microVM under it: the firmware's switch, the group.
                let mut said = column![ui::warning(sandbox_engine::text::fallback(fallback))]
                    .spacing(metrics::GAP_TIGHT);
                if let Some(advice) = sandbox_engine::text::fallback_advice(fallback) {
                    said = said.push(ui::description(advice).size(typography::SMALL_SIZE));
                }
                content = content.push(ui::card(said).width(Length::Fill));
            }
            Some(other) => {
                return super::notice(
                    t::SBX_UNAVAILABLE.get(),
                    sandbox_engine::text::readiness(other, &self.user),
                    None,
                );
            }
        }
        if let Some(form) = &s.form {
            content = content.push(self.form_view(form));
        }
        if let Some(line) = self.moved_line() {
            content = content.push(line);
        }
        match &s.list {
            None => content = content.push(ui::busy_line(t::SBX_READING.get())),
            Some(Err(failure)) => {
                content = content.push(
                    ui::description(sandbox_engine::text::failure(failure, &self.user))
                        .color(p.salmon_text),
                );
            }
            Some(Ok(list)) if list.is_empty() => {
                if s.form.is_none() {
                    content = content
                        .push(ui::description(t::NO_SANDBOX.get()))
                        .push(presets(s, None, true))
                        .push(self.prepare_line());
                }
            }
            Some(Ok(list)) => {
                for sandbox in list {
                    content = content.push(self.sandbox_card(sandbox));
                }
            }
        }
        sherlock_ui::scroll::scroll(content)
            .height(Length::Fill)
            .into()
    }

    /// The import under way, or the last export or import said (lot L-29).
    pub(super) fn moved_line(&self) -> Option<Element<'_, Message>> {
        let s = &self.sandboxes;
        let p = color::palette();
        if s.importing {
            return Some(
                row![
                    ui::spinner(metrics::ICON_SIZE),
                    ui::body(t::SBX_IMPORTING.get())
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center)
                .into(),
            );
        }
        match s.moved.as_ref()? {
            Ok(said) => Some(ui::description(said.as_str()).into()),
            Err(said) => Some(ui::description(said.as_str()).color(p.salmon_text).into()),
        }
    }

    /// The presets, the name, the folder or the file, the advanced panel; « Créer » and
    /// « Annuler »; under them, what is wrong, else what « Créer » will do.
    fn form_view<'a>(&'a self, form: &'a Form) -> Element<'a, Message> {
        let p = color::palette();
        let free = !form.creating;
        let name = ui::text_field(
            t::SBX_NAME.get(),
            &form.name,
            free.then_some((|n| bac(Bac::Name(n))) as fn(String) -> Message),
        )
        .on_submit_maybe(free.then_some(bac(Bac::Create)))
        .width(look::NAME_FIELD_WIDTH);
        let create = match form.creating {
            true => t::CREATING.get(),
            false => t::SBX_CREATE.get(),
        };
        let mut buttons = row![
            name,
            ui::primary_button(create, free.then_some(bac(Bac::Create))),
            ui::secondary_button(t::CANCEL.get(), free.then_some(bac(Bac::Cancel))),
        ];
        if let Some(model) = &form.model {
            buttons = buttons.push(ui::danger_button(
                t::SBX_MODEL_REMOVE.get(),
                free.then(|| bac(Bac::RemoveModel(model.id.clone()))),
            ));
        }
        let buttons = buttons
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
            .wrap()
            .vertical_spacing(metrics::GAP_ICON);
        let mut lines = column![
            ui::section_label(t::SBX_PRESETS.get()),
            presets(&self.sandboxes, Some(form), free),
            self.prepare_line(),
        ]
        .spacing(metrics::GAP_ICON);
        if form.preset.takes_file {
            lines = lines.push(file_line(form, free));
        }
        lines = lines.push(folder_line(form, free));
        lines = lines.push(ui::checkbox(
            t::SBX_ADVANCED.get(),
            form.advanced,
            Some((|on| bac(Bac::Advanced(on))) as fn(bool) -> Message),
        ));
        if form.advanced {
            lines = lines.push(advanced(form, free));
            if form.model.is_none() {
                lines = lines.push(image_line(form, free));
            }
        }
        lines = lines.push(buttons);
        let said: Element<'_, Message> = match (&form.failed, form.creating) {
            (Some(failed), _) => ui::description(failed.as_str()).color(p.salmon_text).into(),
            (None, true) => self.creating(form),
            (None, false) => ui::description(t::SBX_FORM_LINE.get()).into(),
        };
        ui::card(lines.push(said)).width(Length::Fill).into()
    }

    /// The creation under way: its step, the download's bar once its size is known (the
    /// preparation's, when the same image is being prepared), else a spinner.
    fn creating<'a>(&'a self, form: &'a Form) -> Element<'a, Message> {
        let s = &self.sandboxes;
        let mut step = form.step.unwrap_or(Step::Pulling { done: 0, total: 0 });
        if let (Step::Pulling { total: 0, .. }, Some((id, done, total))) = (step, s.preparing)
            && sandbox_engine::spec::preset(id).is_some_and(|p| p.image == form.preset.image)
        {
            step = Step::Pulling { done, total };
        }
        let line = row![
            ui::spinner(metrics::ICON_SIZE),
            ui::body(sandbox_engine::text::step(step)),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        let mut shown = column![line].spacing(metrics::GAP_ICON);
        if let Some(percent) = step.percent() {
            shown = shown.push(ui::progress_bar(f32::from(percent) / 100.0));
        }
        shown
            .push(ui::description(t::SBX_CREATING_LINE.get()).size(typography::SMALL_SIZE))
            .into()
    }

    /// Under the presets: the one whose image is prepared and its share, what failed, or
    /// « Préparer tous les modèles » while some image is missing.
    fn prepare_line(&self) -> Element<'_, Message> {
        let s = &self.sandboxes;
        let p = color::palette();
        // A model's build that failed (lot L-36), said in plain words, its last lines in the
        // code font.
        if let Some(failed) = &s.build_failed {
            let mut lines = failed.lines();
            let mut said =
                column![ui::description(lines.next().unwrap_or_default()).color(p.salmon_text)]
                    .spacing(2);
            for line in lines {
                said = said.push(
                    ui::ellipsis(line)
                        .font(typography::CODE)
                        .size(typography::CODE_SMALL_SIZE)
                        .color(p.text_secondary),
                );
            }
            return said.into();
        }
        if let Some((id, failed)) = &s.prepare_failed {
            let name = preset_texts(id).map_or(*id, |(name, _)| name);
            return ui::description(t::sbx_prepare_failed(name, failed))
                .color(p.salmon_text)
                .into();
        }
        let missing = PRESETS
            .iter()
            .any(|preset| s.image_ready(preset) == Some(false));
        if !missing || s.preparing.is_some() || !s.queue.is_empty() {
            return Space::new().into();
        }
        row![
            ui::secondary_button(t::SBX_PREPARE_ALL.get(), Some(bac(Bac::PrepareAll))),
            ui::description(t::SBX_PREPARE_LINE.get()).size(typography::SMALL_SIZE),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(metrics::GAP_ICON)
        .into()
    }

    /// A sandbox: its name, preset, isolation and kind; its state, network and usage; its
    /// ports, folder and actions; what failed; its timeline when open.
    fn sandbox_card<'a>(&'a self, sandbox: &'a Sandbox) -> Element<'a, Message> {
        let s = &self.sandboxes;
        let p = color::palette();
        let name = sandbox.name();
        let mut badges = row![
            ui::ellipsis(name).font(typography::CODE),
            ui::badge(
                match sandbox.isolation {
                    Isolation::MicroVm => t::SBX_MICROVM.get(),
                    Isolation::Container(_) => t::SBX_CONTAINER.get(),
                },
                match sandbox.isolation {
                    Isolation::MicroVm => theme::Tone::Success,
                    Isolation::Container(_) => theme::Tone::Warning,
                },
                false,
            ),
            ui::badge(
                match sandbox.spec.throwaway {
                    true => t::SBX_THROWAWAY.get(),
                    false => t::SBX_KEPT.get(),
                },
                theme::Tone::Neutral,
                false,
            ),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        if let Some((preset, _)) = sandbox.spec.preset.as_deref().and_then(preset_texts) {
            badges = badges.push(
                ui::ellipsis(preset)
                    .size(typography::SMALL_SIZE)
                    .color(p.text_secondary),
            );
        }
        let image = ui::ellipsis(sandbox.spec.image.as_str())
            .size(typography::SMALL_SIZE)
            .color(p.text_tertiary);
        // « échec » while its last start failed and it is not running (lot L-42).
        let failed = sandbox.state != State::Running
            && (sandbox.failed.is_some() || s.failed.as_ref().is_some_and(|(n, _)| n == name));
        let tint = match sandbox.state {
            _ if failed => p.salmon_text.into(),
            State::Running => p.accent.into(),
            State::Frozen => p.amber.into(),
            _ => p.text_tertiary.into(),
        };
        let said = match failed {
            true => t::SBX_FAILED.get().to_owned(),
            false => sandbox_engine::text::state(sandbox.state),
        };
        let mut facts = column![
            state_line(tint, said),
            ui::ellipsis(network_line(&sandbox.spec.network))
                .size(typography::SMALL_SIZE)
                .color(p.text_secondary),
        ]
        .spacing(2)
        .width(look::FACTS_WIDTH);
        if let Some(live) = s.live.get(name).filter(|_| sandbox.state == State::Running) {
            facts = facts.push(
                ui::ellipsis(t::sbx_usage(
                    live.cpu,
                    live.last.memory,
                    u64::from(sandbox.spec.memory_mib) << 20,
                ))
                .size(typography::SMALL_SIZE)
                .color(p.text_secondary),
            );
        }
        let head = row![
            column![badges.wrap().vertical_spacing(metrics::GAP_TIGHT), image]
                .spacing(2)
                .width(Length::Fill),
            facts
        ]
        .spacing(metrics::GAP_ROW)
        .align_y(Alignment::Center);
        let mut card = column![head].spacing(metrics::GAP_ICON);
        if let Some(folder) = &sandbox.spec.folder {
            card = card.push(
                ui::description(t::sbx_folder(
                    &self.shown_path(&folder.host),
                    folder.writable,
                ))
                .size(typography::SMALL_SIZE),
            );
        }
        if sandbox.state == State::Running {
            for &(inside, host) in sandbox
                .ports
                .iter()
                .filter(|(inside, _)| *inside != sandbox_engine::engine::GUEST_PORT)
            {
                card = card.push(
                    row![
                        ui::ellipsis(format!("{inside} → 127.0.0.1:{host}"))
                            .font(typography::CODE)
                            .size(typography::CODE_SMALL_SIZE),
                        ui::secondary_button(t::SBX_BROWSE.get(), Some(bac(Bac::Browse(host)))),
                    ]
                    .spacing(metrics::GAP_ICON)
                    .align_y(Alignment::Center),
                );
            }
        }
        card = card.push(self.sandbox_actions(sandbox, false));
        card = card.extend(self.sandbox_failed(sandbox));
        ui::card(card).width(Length::Fill).into()
    }

    /// What failed on `sandbox` last, its disk full, or its terminal that did not open.
    pub(super) fn sandbox_failed<'a>(
        &'a self,
        sandbox: &'a Sandbox,
    ) -> Option<Element<'a, Message>> {
        let s = &self.sandboxes;
        let p = color::palette();
        let name = sandbox.name();
        let failed = s
            .failed
            .as_ref()
            .filter(|(n, _)| n == name)
            .map(|(_, said)| said.clone())
            .or_else(|| {
                // Kept by the engine (lot L-42): said after the Lab is opened again too.
                sandbox
                    .failed
                    .clone()
                    .filter(|_| sandbox.state != State::Running)
            })
            .or_else(|| {
                s.full
                    .iter()
                    .any(|n| n == name)
                    .then(|| t::SBX_DISK_FULL.get().to_owned())
            })
            .or_else(|| {
                (s.shell_failed.as_deref() == Some(name)).then(|| t::SHELL_FAILED.get().to_owned())
            });
        failed.map(|failed| ui::description(failed).color(p.salmon_text).into())
    }

    /// A path under the home folder written from `~`.
    pub(super) fn shown_path(&self, path: &std::path::Path) -> String {
        match path.strip_prefix(&self.sandboxes.engine.home) {
            Ok(inside) => format!("~/{}", inside.display()),
            Err(_) => path.display().to_string(),
        }
    }

    /// « Terminal », « Figer », « Arrêter » while it runs; « Reprendre » frozen; « Démarrer »
    /// stopped; « Détails » and « Supprimer » always, the last asking first. On the sandbox's
    /// `page` (lot L-23): « Terminal » always (it starts the sandbox first), « Redémarrer »,
    /// an agent's installs while it runs, no « Détails ».
    pub(super) fn sandbox_actions<'a>(
        &'a self,
        sandbox: &'a Sandbox,
        page: bool,
    ) -> Element<'a, Message> {
        let s = &self.sandboxes;
        let name = sandbox.name();
        let buttons = Row::new()
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
        if let Some((_, act)) = s.busy.as_ref().filter(|(n, _)| n == name) {
            return row![
                ui::spinner(metrics::ICON_SIZE),
                ui::description(acting(*act)),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
            .into();
        }
        if s.confirm.as_deref() == Some(name) {
            return buttons
                .push(ui::description(t::sbx_remove_ask(name)))
                .push(ui::danger_button(
                    t::SBX_REMOVE.get(),
                    Some(bac(Bac::Do(name.to_owned(), Act::Remove))),
                ))
                .push(ui::secondary_button(
                    t::CANCEL.get(),
                    Some(bac(Bac::CancelRemove)),
                ))
                .wrap()
                .vertical_spacing(metrics::GAP_ICON)
                .into();
        }
        let free = s.busy.is_none();
        let press =
            |label: &'a str, message: Bac| ui::secondary_button(label, free.then(|| bac(message)));
        let act = |act| Bac::Do(name.to_owned(), act);
        let mut terminal = ui::primary_button(
            t::TERMINAL.get(),
            free.then(|| bac(Bac::Shell(name.to_owned()))),
        );
        // Ctrl + T on the page only: in the list, it would not say which sandbox.
        if page {
            terminal = terminal.tooltip(t::KEY_TERMINAL.get());
        }
        let mut buttons = match (sandbox.state, page) {
            (State::Running, _) => buttons
                .push(terminal)
                .push(press(t::FREEZE.get(), act(Act::Freeze))),
            (State::Frozen, _) => buttons
                .extend(page.then(|| terminal.into()))
                .push(press(t::THAW.get(), act(Act::Thaw))),
            (_, true) => buttons
                .push(terminal)
                .push(press(t::SBX_START.get(), act(Act::Start))),
            (_, false) => buttons.push(ui::primary_button(
                t::SBX_START.get(),
                free.then(|| bac(act(Act::Start))),
            )),
        };
        if matches!(sandbox.state, State::Running | State::Frozen) {
            if page {
                buttons = buttons.push(press(t::SBX_RESTART.get(), act(Act::Restart)));
            }
            buttons = buttons.push(press(t::SBX_STOP.get(), act(Act::Stop)));
        }
        if page
            && sandbox.state == State::Running
            && let Some(preset) = sandbox
                .spec
                .preset
                .as_deref()
                .and_then(sandbox_engine::spec::preset)
        {
            for (id, _) in preset.installs {
                if let Some(label) = install_label(id) {
                    buttons = buttons.push(press(label, Bac::Install(name.to_owned(), id)));
                }
            }
        }
        match page {
            true => {
                buttons = buttons
                    .push(press(t::SBX_DUPLICATE.get(), act(Act::Duplicate)))
                    .push(press(t::SBX_EXPORT.get(), Bac::Export(name.to_owned())))
                    .push(press(t::SBX_MODEL_SAVE.get(), Bac::AskModel))
            }
            false => {
                buttons = buttons.push(press(t::SBX_DETAILS.get(), Bac::Open(name.to_owned())))
            }
        }
        buttons
            .push(ui::danger_button(
                t::SBX_REMOVE.get(),
                free.then(|| bac(Bac::AskRemove(name.to_owned()))),
            ))
            .wrap()
            .vertical_spacing(metrics::GAP_ICON)
            .into()
    }

    /// The note and « Prendre un instantané », then the snapshots, latest first, on a line:
    /// each its age, note and size, « Restaurer » and « Cloner ».
    pub(super) fn timeline<'a>(&'a self, sandbox: &'a Sandbox) -> Element<'a, Message> {
        let s = &self.sandboxes;
        let p = color::palette();
        let name = sandbox.name();
        let free = s.busy.is_none();
        let take = row![
            ui::text_field(
                t::SBX_NOTE.get(),
                &s.note,
                free.then_some((|n| bac(Bac::Note(n))) as fn(String) -> Message),
            )
            .on_submit_maybe(free.then(|| bac(Bac::Snapshot(name.to_owned()))))
            .width(look::NAME_FIELD_WIDTH),
            ui::secondary_button(
                t::SBX_TAKE.get(),
                free.then(|| bac(Bac::Snapshot(name.to_owned()))),
            ),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        let mut lines =
            column![ui::section_label(t::SBX_SNAPSHOTS.get()), take].spacing(metrics::GAP_ICON);
        let snapshots = match &s.snapshots {
            None => {
                return lines
                    .push(ui::busy_line(t::SBX_SNAPSHOTS_READING.get()))
                    .into();
            }
            Some(Err(failure)) => {
                return lines
                    .push(
                        ui::description(sandbox_engine::text::failure(failure, &self.user))
                            .color(p.salmon_text),
                    )
                    .into();
            }
            Some(Ok(snapshots)) => snapshots,
        };
        if snapshots.is_empty() {
            return lines.push(ui::description(t::SBX_NO_SNAPSHOT.get())).into();
        }
        let count = snapshots.len();
        for (n, snapshot) in snapshots.iter().enumerate() {
            lines = lines.push(self.moment(name, snapshot, n + 1 == count, free));
        }
        lines.into()
    }

    /// A snapshot on the timeline: its dot and the line down to the next.
    fn moment<'a>(
        &'a self,
        name: &'a str,
        snapshot: &'a Snapshot,
        last: bool,
        free: bool,
    ) -> Element<'a, Message> {
        let p = color::palette();
        let dot = container(Space::new())
            .width(look::DOT)
            .height(look::DOT)
            .style(look::dot(p.accent.into()));
        let mut rail = column![dot]
            .align_x(Alignment::Center)
            .width(look::RAIL_WIDTH);
        if !last {
            rail = rail.push(
                container(Space::new())
                    .width(metrics::BORDER_WIDTH)
                    .height(Length::Fill)
                    .style(look::divider),
            );
        }
        let note = match snapshot.note.is_empty() {
            true => t::SBX_NO_NOTE.get().to_owned(),
            false => snapshot.note.clone(),
        };
        let texts = column![
            ui::ellipsis(note).font(typography::UI_MEDIUM),
            ui::ellipsis(t::sbx_taken(
                self.now_or_clock() - snapshot.created,
                snapshot.size
            ))
            .size(typography::SMALL_SIZE)
            .color(p.text_secondary),
        ]
        .spacing(2)
        .width(Length::Fill);
        let buttons = row![
            ui::secondary_button(
                t::SBX_RESTORE.get(),
                free.then(|| bac(Bac::Restore(name.to_owned(), snapshot.tag.clone()))),
            ),
            ui::secondary_button(
                t::SBX_CLONE.get(),
                free.then(|| bac(Bac::Clone(name.to_owned(), snapshot.tag.clone()))),
            ),
        ]
        .spacing(metrics::GAP_ICON);
        row![
            rail,
            row![texts, buttons]
                .spacing(metrics::GAP_ROW)
                .align_y(Alignment::Center)
                .padding(iced::Padding {
                    bottom: metrics::GAP_ICON,
                    ..iced::Padding::ZERO
                })
        ]
        .spacing(metrics::GAP_ICON)
        .height(Length::Shrink)
        .into()
    }

    /// The time of the last read of Docker, else the clock's: the snapshots' ages.
    pub(super) fn now_or_clock(&self) -> i64 {
        match self.now {
            0 => appearance_config::epoch_now(),
            now => now,
        }
    }
}

/// A badge of a text made here (`ui::badge` borrows its label).
pub(super) fn owned_badge<'a>(label: String, tone: theme::Tone) -> Element<'a, Message> {
    let (vertical, horizontal) = metrics::BADGE_PADDING;
    container(
        iced::widget::text(label)
            .font(typography::UI)
            .size(typography::BADGE_SIZE),
    )
    .padding([vertical, horizontal])
    .style(theme::badge(tone, false))
    .into()
}

/// What the engine is doing on a sandbox, said on its card meanwhile.
pub(super) fn acting(act: Act) -> &'static str {
    match act {
        Act::Start => t::SBX_STARTING.get(),
        Act::Stop => t::SBX_STOPPING.get(),
        Act::Freeze => t::SBX_FREEZING.get(),
        Act::Thaw => t::SBX_THAWING.get(),
        Act::Remove => t::SBX_REMOVING.get(),
        Act::Snapshot => t::SBX_SNAPSHOTTING.get(),
        Act::Restore => t::SBX_RESTORING.get(),
        Act::Clone => t::SBX_CLONING.get(),
        Act::Restart => t::SBX_RESTARTING.get(),
        Act::Change => t::SBX_APPLYING.get(),
        Act::Duplicate => t::SBX_DUPLICATING.get(),
        Act::Export => t::SBX_EXPORTING.get(),
        Act::SaveModel => t::SBX_MODEL_SAVING.get(),
    }
}

/// The presets as tiles: each its name, whether its image is there (« Prête », « À
/// télécharger », the share of its download), its line and network; the chosen one marked.
/// `chosen` is the form's; without a form, a tile opens it.
fn presets<'a>(s: &'a Sandboxes, form: Option<&Form>, free: bool) -> Element<'a, Message> {
    let p = color::palette();
    let chosen = form.map(|f| match f.model {
        Some(_) => "",
        None => f.preset.id,
    });
    let chosen_model = form.and_then(|f| f.model.as_ref()).map(|m| m.id.clone());
    let mut tiles = Row::new().spacing(metrics::GAP_ICON);
    for preset in PRESETS.iter() {
        let Some((name, line)) = preset_texts(preset.id) else {
            continue;
        };
        let selected = chosen == Some(preset.id);
        let preparing = s.preparing.filter(|(id, _, _)| {
            sandbox_engine::spec::preset(id).is_some_and(|p| p.image == preset.image)
        });
        let badge: Option<Element<'a, Message>> = match (preparing, s.image_ready(preset)) {
            (Some((_, done, total)), _) => {
                let percent = match total {
                    0 => 0,
                    total => (done.min(total) * 100 / total) as u8,
                };
                Some(owned_badge(t::percent(percent), theme::Tone::Neutral))
            }
            (None, Some(true)) => Some(ui::badge(
                t::SBX_IMAGE_READY.get(),
                theme::Tone::Success,
                false,
            )),
            (None, Some(false)) => Some(ui::badge(
                t::SBX_IMAGE_MISSING.get(),
                theme::Tone::Neutral,
                false,
            )),
            (None, None) => None,
        };
        let mut title = Row::new()
            .push(
                ui::ellipsis(name)
                    .font(typography::UI_SEMIBOLD)
                    .width(Length::Fill),
            )
            .spacing(metrics::GAP_TIGHT)
            .align_y(Alignment::Center);
        if let Some(badge) = badge {
            title = title.push(badge);
        }
        let foot: Element<'a, Message> = match preparing {
            Some((_, done, total)) if total > 0 => {
                ui::progress_bar(done.min(total) as f32 / total as f32)
            }
            _ => ui::ellipsis(network_word(preset))
                .size(typography::SMALL_SIZE)
                .color(p.text_tertiary)
                .into(),
        };
        let content = container(
            column![
                title,
                ui::description(line).size(typography::SMALL_SIZE),
                space::vertical(),
                foot,
            ]
            .spacing(2),
        )
        .padding(metrics::GAP_ICON)
        .width(look::PRESET_WIDTH)
        .height(look::PRESET_HEIGHT)
        .style(theme::list_row(selected));
        let message = match chosen {
            Some(_) => Bac::Preset(preset.id),
            None => Bac::NewFrom(preset.id),
        };
        tiles = tiles.push(ui::picture_choice(
            content,
            metrics::LIST_ROW_RADIUS,
            free.then(|| bac(message)),
        ));
    }
    // The models of one's own after them (lot L-30), « Mon modèle » on each.
    for model in &s.models {
        let selected = chosen_model.as_deref() == Some(model.id.as_str());
        let from = model
            .spec
            .preset
            .as_deref()
            .and_then(preset_texts)
            .map_or(t::SBX_MODEL_LINE.get().to_owned(), |(name, _)| {
                t::sbx_model_from(name)
            });
        let content = container(
            column![
                row![
                    ui::ellipsis(model.name.as_str())
                        .font(typography::UI_SEMIBOLD)
                        .width(Length::Fill),
                    ui::badge(t::SBX_MODEL_BADGE.get(), theme::Tone::Neutral, false),
                ]
                .spacing(metrics::GAP_TIGHT)
                .align_y(Alignment::Center),
                ui::description(from).size(typography::SMALL_SIZE),
                space::vertical(),
                ui::ellipsis(network_line(&model.spec.network))
                    .size(typography::SMALL_SIZE)
                    .color(p.text_tertiary),
            ]
            .spacing(2),
        )
        .padding(metrics::GAP_ICON)
        .width(look::PRESET_WIDTH)
        .height(look::PRESET_HEIGHT)
        .style(theme::list_row(selected));
        tiles = tiles.push(ui::picture_choice(
            content,
            metrics::LIST_ROW_RADIUS,
            free.then(|| bac(Bac::FromModel(model.id.clone()))),
        ));
    }
    tiles
        .push(dockerfile_tile(s, free))
        .wrap()
        .vertical_spacing(metrics::GAP_ICON)
        .into()
}

/// « Depuis un Dockerfile… » (lot L-36): a model built from a project's Dockerfile; while it
/// builds, its name, the step under way (« Étape 2 sur 5 : RUN apt-get install… ») and its
/// bar.
fn dockerfile_tile(s: &Sandboxes, free: bool) -> Element<'_, Message> {
    let p = color::palette();
    let content = match &s.building {
        Some(building) => {
            let (line, share) = match &building.step {
                Some(step) => (
                    sandbox_engine::text::build_step(step),
                    step.step.saturating_sub(1) as f32 / step.total.max(1) as f32,
                ),
                None => (t::SBX_BUILD_STARTING.get().to_owned(), 0.0),
            };
            column![
                row![
                    ui::ellipsis(building.name.as_str())
                        .font(typography::UI_SEMIBOLD)
                        .width(Length::Fill),
                    ui::spinner(metrics::ICON_SIZE),
                ]
                .spacing(metrics::GAP_TIGHT)
                .align_y(Alignment::Center),
                ui::ellipsis(line).size(typography::SMALL_SIZE),
                space::vertical(),
                ui::progress_bar(share),
            ]
            .spacing(2)
        }
        None => column![
            ui::ellipsis(t::SBX_DOCKERFILE.get()).font(typography::UI_SEMIBOLD),
            ui::description(t::SBX_DOCKERFILE_LINE.get()).size(typography::SMALL_SIZE),
            space::vertical(),
            ui::ellipsis("podman build")
                .font(typography::CODE)
                .size(typography::SMALL_SIZE)
                .color(p.text_tertiary),
        ]
        .spacing(2),
    };
    let content = container(content)
        .padding(metrics::GAP_ICON)
        .width(look::PRESET_WIDTH)
        .height(look::PRESET_HEIGHT)
        .style(theme::list_row(false));
    ui::picture_choice(
        content,
        metrics::LIST_ROW_RADIUS,
        (free && s.building.is_none()).then(|| bac(Bac::Dockerfile)),
    )
    .into()
}

/// « Réseau coupé », « Réseau ouvert », « Liste autorisée »: a preset's network.
fn network_word(preset: &Preset) -> &'static str {
    match crate::app::sandboxes::preset_network(preset) {
        NetworkChoice::Cut => t::NETWORK_CUT.get(),
        NetworkChoice::Open => t::NETWORK_OPEN.get(),
        NetworkChoice::Allow => t::SBX_NETWORK_LISTED.get(),
    }
}

/// « Dossier partagé »: the folder chosen and whether it is writable, « Choisir un
/// dossier… », « Retirer ».
pub(super) fn folder_line(form: &Form, free: bool) -> Element<'_, Message> {
    let p = color::palette();
    let mut line = Row::new()
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .push(ui::body(t::SBX_FOLDER.get()).width(look::FIELD_LABEL_WIDTH));
    match &form.folder {
        Some(folder) => {
            line = line
                .push(
                    ui::ellipsis(folder.display().to_string())
                        .font(typography::CODE)
                        .size(typography::CODE_SMALL_SIZE),
                )
                .push(ui::checkbox(
                    t::SBX_WRITABLE.get(),
                    form.writable,
                    free.then_some((|on| bac(Bac::Writable(on))) as fn(bool) -> Message),
                ))
                .push(ui::secondary_button(
                    t::SBX_REMOVE_FOLDER.get(),
                    free.then(|| bac(Bac::NoFolder)),
                ));
        }
        None => {
            line = line
                .push(ui::description(t::SBX_NO_FOLDER.get()).color(p.text_secondary))
                .push(ui::secondary_button(
                    t::SBX_CHOOSE_FOLDER.get(),
                    free.then(|| bac(Bac::ChooseFolder)),
                ));
        }
    }
    let hint = ui::description(t::sbx_folder_inside(sandbox_engine::spec::FOLDER_INSIDE))
        .size(typography::SMALL_SIZE);
    column![line.wrap().vertical_spacing(metrics::GAP_ICON), hint]
        .spacing(2)
        .into()
}

/// « Fichier à examiner »: the file chosen, « Choisir le fichier… ».
fn file_line(form: &Form, free: bool) -> Element<'_, Message> {
    let p = color::palette();
    let chosen: Element<'_, Message> = match &form.file {
        Some(file) => ui::ellipsis(file.display().to_string())
            .font(typography::CODE)
            .size(typography::CODE_SMALL_SIZE)
            .into(),
        None => ui::description(t::SBX_NO_FILE.get())
            .color(p.text_secondary)
            .into(),
    };
    let line = row![
        ui::body(t::SBX_FILE.get()).width(look::FIELD_LABEL_WIDTH),
        chosen,
        ui::secondary_button(t::SBX_CHOOSE_FILE.get(), free.then(|| bac(Bac::ChooseFile))),
    ]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Center)
    .wrap()
    .vertical_spacing(metrics::GAP_ICON);
    let hint = ui::description(t::sbx_file_inside(sandbox_engine::spec::SUSPECT_INSIDE))
        .size(typography::SMALL_SIZE);
    column![line, hint].spacing(2).into()
}

/// The advanced panel: processors, memory, disk, network and its domains, ports, kept or not.
pub(super) fn advanced(form: &Form, free: bool) -> Element<'_, Message> {
    let sizes = row![
        field(
            t::SBX_CPUS.get(),
            ui::dropdown(
                CPUS.to_vec(),
                Some(form.cpus),
                |cpus| bac(Bac::Cpus(cpus)),
                look::SIZE_MENU_WIDTH,
            ),
        ),
        field(
            t::SBX_MEMORY.get(),
            ui::dropdown(
                MEMORIES.iter().copied().map(Mib).collect(),
                Some(Mib(form.memory)),
                |m| bac(Bac::Memory(m)),
                look::SIZE_MENU_WIDTH,
            ),
        ),
        field(
            t::SBX_DISK.get(),
            ui::dropdown(
                DISKS.iter().copied().map(Gib).collect(),
                Some(Gib(form.disk)),
                |d| bac(Bac::Disk(d)),
                look::SIZE_MENU_WIDTH,
            ),
        ),
    ]
    .spacing(metrics::GAP_ROW)
    .wrap()
    .vertical_spacing(metrics::GAP_ICON);
    let mut network = row![field(
        t::SBX_NETWORK.get(),
        ui::dropdown(
            NetworkChoice::ALL.to_vec(),
            Some(form.network),
            |n| bac(Bac::Network(n)),
            look::NETWORK_MENU_WIDTH,
        ),
    )]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Center);
    if form.network == NetworkChoice::Allow {
        network = network.push(
            ui::text_field(
                t::SBX_DOMAINS.get(),
                &form.domains,
                free.then_some((|d| bac(Bac::Domains(d))) as fn(String) -> Message),
            )
            .width(Length::Fill),
        );
    }
    let ports = field(
        t::SBX_PORTS_LABEL.get(),
        ui::text_field(
            t::SBX_PORTS.get(),
            &form.ports,
            free.then_some((|d| bac(Bac::Ports(d))) as fn(String) -> Message),
        )
        .width(look::NAME_FIELD_WIDTH),
    );
    let kept = ui::checkbox(
        t::SBX_PERSISTENT.get(),
        form.persistent,
        free.then_some((|on| bac(Bac::Persistent(on))) as fn(bool) -> Message),
    );
    container(column![sizes, network, ports, kept].spacing(metrics::GAP_ICON))
        .padding([metrics::GAP_ICON, 0.0])
        .into()
}

/// The new sandbox's image (lot L-31): the preset's, or one of one's own from a registry.
fn image_line(form: &Form, free: bool) -> Element<'_, Message> {
    let line = field(
        t::SBX_FACT_IMAGE.get(),
        ui::text_field(
            form.preset.image,
            &form.image,
            free.then_some((|i| bac(Bac::Image(i))) as fn(String) -> Message),
        )
        .font(typography::CODE)
        .width(Length::Fill),
    );
    let hint = ui::description(t::SBX_IMAGE_LINE.get()).size(typography::SMALL_SIZE);
    column![line, hint].spacing(2).into()
}

/// A field of the advanced panel: its label, then its control.
fn field<'a>(label: &'static str, control: impl Into<Element<'a, Message>>) -> Row<'a, Message> {
    row![
        ui::body(label).width(look::FIELD_LABEL_WIDTH),
        control.into()
    ]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Center)
}

/// A sandbox's network on its card: « Réseau coupé », « Réseau ouvert », « Réseau limité à 10
/// domaines ».
pub(super) fn network_line(network: &sandbox_engine::spec::Network) -> String {
    use sandbox_engine::spec::Network;
    match network {
        Network::Cut => t::NETWORK_CUT.get().to_owned(),
        Network::Open => t::NETWORK_OPEN.get().to_owned(),
        Network::Allow { domains } => t::sbx_network_domains(domains.len()),
    }
}

/// The presets of `sandbox-engine` (`sandbox.ftl`): each its name and line.
const PRESET_TEXTS: [(&str, Tr, Tr); 8] = [
    (
        "linux",
        Tr("sandbox-preset-linux"),
        Tr("sandbox-preset-linux-line"),
    ),
    (
        "python",
        Tr("sandbox-preset-python"),
        Tr("sandbox-preset-python-line"),
    ),
    (
        "node",
        Tr("sandbox-preset-node"),
        Tr("sandbox-preset-node-line"),
    ),
    (
        "rust",
        Tr("sandbox-preset-rust"),
        Tr("sandbox-preset-rust-line"),
    ),
    ("go", Tr("sandbox-preset-go"), Tr("sandbox-preset-go-line")),
    (
        "agent",
        Tr("sandbox-preset-agent"),
        Tr("sandbox-preset-agent-line"),
    ),
    (
        "browser",
        Tr("sandbox-preset-browser"),
        Tr("sandbox-preset-browser-line"),
    ),
    (
        "suspect",
        Tr("sandbox-preset-suspect"),
        Tr("sandbox-preset-suspect-line"),
    ),
];

/// A preset's name and line.
pub fn preset_texts(id: &str) -> Option<(&'static str, &'static str)> {
    PRESET_TEXTS
        .iter()
        .find(|(i, ..)| *i == id)
        .map(|(_, name, line)| (name.get(), line.get()))
}

/// The button of an AI agent's install.
pub fn install_label(id: &str) -> Option<&'static str> {
    match id {
        "claude-code" => Some(Tr("lab-sbx-install-claude").get()),
        "codex" => Some(Tr("lab-sbx-install-codex").get()),
        _ => None,
    }
}

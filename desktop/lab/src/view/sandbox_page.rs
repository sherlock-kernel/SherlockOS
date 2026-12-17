//! A sandbox's page (lot L-23): its name and « Retour », its state and actions, then its tabs:
//! « Vue d'ensemble » (what it is and uses, live), « Instantanés » (its timeline), « Réglages »
//! (its sizes, network, ports and folder, applied by making it again).

use iced::widget::{Column, Row, column, row};
use iced::{Alignment, Element, Length};
use sandbox_engine::{Isolation, Sandbox, State};
use sherlock_ui::component as ui;
use sherlock_ui::lab::{self as look, text as t};
use sherlock_ui::{color, metrics, theme, typography};

use super::sandboxes::{advanced, folder_line, network_line, preset_texts};
use crate::app::{Act, App, Bac, Message, Page, Tab, Transfer};

/// The entries of a folder shown at most; the others are counted.
const SHOWN_ENTRIES: usize = 300;

fn bac(message: Bac) -> Message {
    Message::Sandbox(message)
}

impl App {
    /// The open page's sandbox, while it is listed.
    pub(super) fn open_page(&self) -> Option<(&Page, &Sandbox)> {
        let s = &self.sandboxes;
        let page = s.page.as_ref()?;
        Some((page, s.get(&page.name)?))
    }

    /// The page's title: the sandbox's name, its preset and image; « Retour ».
    pub(super) fn page_heading<'a>(&'a self, sandbox: &'a Sandbox) -> Element<'a, Message> {
        let preset = sandbox.spec.preset.as_deref().and_then(preset_texts);
        let line = match preset {
            Some((preset, _)) => format!("{preset} · {}", sandbox.spec.image),
            None => sandbox.spec.image.clone(),
        };
        super::heading(
            sandbox.name(),
            line,
            Some(ui::secondary_button(t::BACK.get(), Some(bac(Bac::Close))).into()),
        )
    }

    /// Its state and actions, its tabs, the tab open.
    pub(super) fn sandbox_page<'a>(
        &'a self,
        page: &'a Page,
        sandbox: &'a Sandbox,
    ) -> Element<'a, Message> {
        let mut head = column![
            self.page_state(sandbox),
            self.sandbox_actions(sandbox, true)
        ]
        .spacing(metrics::GAP_ICON)
        .extend(self.sandbox_failed(sandbox))
        .extend(self.moved_line());
        // « Enregistrer comme modèle »: its name, then « Enregistrer » (lot L-30).
        if let Some(name) = &page.model_name {
            let free = self.sandboxes.busy.is_none();
            let ready = free && !name.trim().is_empty();
            head = head.push(
                row![
                    ui::text_field(
                        t::SBX_MODEL_NAME.get(),
                        name,
                        free.then_some((|n| bac(Bac::ModelName(n))) as fn(String) -> Message),
                    )
                    .on_submit_maybe(ready.then(|| bac(Bac::SaveModel)))
                    .width(look::NAME_FIELD_WIDTH),
                    ui::primary_button(t::SBX_MODEL_KEEP.get(), ready.then(|| bac(Bac::SaveModel))),
                    ui::secondary_button(t::CANCEL.get(), free.then(|| bac(Bac::CancelModel))),
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center)
                .wrap()
                .vertical_spacing(metrics::GAP_ICON),
            );
            head = head
                .push(ui::description(t::SBX_MODEL_SAVE_LINE.get()).size(typography::small_size()));
        }
        let tabs = Tab::ALL
            .iter()
            .fold(Row::new().spacing(metrics::GAP_TIGHT), |tabs, &tab| {
                let label = match tab {
                    Tab::Overview => t::SBX_TAB_OVERVIEW.get(),
                    Tab::Files => t::SBX_TAB_FILES.get(),
                    Tab::Logs => t::SBX_TAB_LOGS.get(),
                    Tab::Snapshots => t::SBX_SNAPSHOTS.get(),
                    Tab::Settings => t::SBX_TAB_SETTINGS.get(),
                };
                tabs.push(
                    ui::chip(label, page.tab == tab, Some(bac(Bac::Tab(tab))))
                        .tooltip(t::KEY_TABS.get()),
                )
            });
        let open = match page.tab {
            Tab::Overview => self.overview(sandbox),
            Tab::Files => self.files(page, sandbox),
            Tab::Logs => logs(page),
            Tab::Snapshots => self.timeline(sandbox),
            Tab::Settings => self.settings(page, sandbox),
        };
        let content = column![
            ui::card(head).width(Length::Fill),
            tabs.wrap().vertical_spacing(metrics::GAP_TIGHT),
            ui::card(open).width(Length::Fill),
        ]
        .spacing(look::PAGE_GAP);
        sherlock_ui::scroll::scroll(content)
            .height(Length::Fill)
            .into()
    }

    /// Its badges, then its state and since when it runs.
    fn page_state<'a>(&'a self, sandbox: &'a Sandbox) -> Element<'a, Message> {
        let p = color::palette();
        let (isolation, tone) = match sandbox.isolation {
            Isolation::MicroVm => (t::SBX_MICROVM.get(), theme::Tone::Success),
            Isolation::Container(_) => (t::SBX_CONTAINER.get(), theme::Tone::Warning),
        };
        let kind = match sandbox.spec.throwaway {
            true => t::SBX_THROWAWAY.get(),
            false => t::SBX_KEPT.get(),
        };
        // Since when it runs, beside its state's pill (lot L-43).
        let since = match sandbox.state {
            State::Running if sandbox.started > 0 => {
                Some(t::running_since(self.now_or_clock() - sandbox.started))
            }
            _ => None,
        };
        row![
            self.state_pill(sandbox),
            ui::badge(isolation, tone, false),
            ui::badge(kind, theme::Tone::Neutral, false),
        ]
        .extend(since.map(|since| {
            ui::ellipsis(since)
                .size(typography::small_size())
                .color(p.text_secondary)
                .into()
        }))
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(metrics::GAP_TIGHT)
        .into()
    }

    /// « Vue d'ensemble »: a line per fact, its label on the left; the processor and the
    /// memory with their bars while it runs, read every three seconds.
    fn overview<'a>(&'a self, sandbox: &'a Sandbox) -> Element<'a, Message> {
        let p = color::palette();
        let spec = &sandbox.spec;
        let live = self
            .sandboxes
            .live
            .get(sandbox.name())
            .filter(|_| sandbox.state == State::Running);
        let small = |said: String| {
            ui::description(said)
                .size(typography::small_size())
                .color(p.text_secondary)
        };
        let mut facts = Column::new().spacing(metrics::GAP_ICON);
        let isolation = match sandbox.isolation {
            Isolation::MicroVm => t::SBX_ISOLATION_MICROVM.get().to_owned(),
            Isolation::Container(fallback) => format!(
                "{} {}",
                t::SBX_ISOLATION_CONTAINER.get(),
                sandbox_engine::text::fallback(fallback)
            ),
        };
        facts = facts.push(fact(t::SBX_FACT_ISOLATION.get(), ui::body(isolation)));
        let cpu: Element<'a, Message> = match live {
            Some(live) => {
                let shown = live.cpu.unwrap_or(0.0);
                let share = shown / (100.0 * f32::from(spec.cpus.max(1)));
                column![
                    ui::body(match live.cpu {
                        Some(cpu) => t::sbx_cpu_now(cpu),
                        None => t::sbx_cpus(spec.cpus),
                    }),
                    ui::progress_bar(share.clamp(0.0, 1.0)),
                    small(t::sbx_cpus(spec.cpus)),
                ]
                .spacing(2)
                .into()
            }
            None => column![
                ui::body(t::sbx_cpus(spec.cpus)),
                small(t::SBX_STOPPED_USAGE.get().to_owned()),
            ]
            .spacing(2)
            .into(),
        };
        facts = facts.push(fact(t::SBX_FACT_CPU.get(), cpu));
        let total = u64::from(spec.memory_mib) << 20;
        let memory: Element<'a, Message> = match live {
            Some(live) => column![
                ui::body(t::sbx_memory_of(live.last.memory, total)),
                ui::progress_bar((live.last.memory as f32 / total.max(1) as f32).clamp(0.0, 1.0)),
            ]
            .spacing(2)
            .into(),
            None => ui::body(t::size_mib(u64::from(spec.memory_mib))).into(),
        };
        facts = facts.push(fact(t::SBX_FACT_MEMORY.get(), memory));
        let limit = u64::from(spec.disk_gib) << 30;
        let mut disk = column![ui::body(t::sbx_disk_of(sandbox.disk, spec.disk_gib))].spacing(2);
        if let Some(used) = sandbox.disk {
            disk = disk.push(ui::progress_bar(
                (used as f32 / limit.max(1) as f32).clamp(0.0, 1.0),
            ));
        }
        facts = facts.push(fact(t::SBX_FACT_DISK.get(), disk));
        let mut network = column![ui::body(network_line(&spec.network))].spacing(2);
        if let sandbox_engine::spec::Network::Allow { domains } = &spec.network {
            network = network.push(small(domains.join(", ")));
        }
        facts = facts.push(fact(t::SBX_FACT_NETWORK.get(), network));
        let folder: Element<'a, Message> = match &spec.folder {
            Some(folder) => ui::body(t::sbx_folder(
                &self.shown_path(&folder.host),
                folder.writable,
            ))
            .into(),
            None => ui::body(t::SBX_NO_FOLDER.get()).into(),
        };
        facts = facts.push(fact(t::SBX_FOLDER.get(), folder));
        facts = facts.push(fact(t::SBX_FACT_PORTS.get(), ports(sandbox)));
        facts = facts.push(fact(
            t::SBX_FACT_IMAGE.get(),
            ui::ellipsis(spec.image.as_str())
                .font(typography::code())
                .size(typography::code_small_size()),
        ));
        if sandbox.created > 0 {
            facts = facts.push(fact(
                t::SBX_FACT_MADE.get(),
                ui::body(t::sbx_made_ago(self.now_or_clock() - sandbox.created)),
            ));
        }
        facts.into()
    }

    /// « Fichiers »: the folder's path, « Dossier parent » and « Envoyer un fichier… », or files
    /// dropped from Evidence (lot L-33); its
    /// entries, folders first: a folder opens on a click, each entry has « Télécharger »
    /// (copied to the downloads folder); what the last copy did. A stopped sandbox is started
    /// first.
    fn files<'a>(&'a self, page: &'a Page, sandbox: &'a Sandbox) -> Element<'a, Message> {
        use sandbox_engine::files::{Kind, parent};
        let p = color::palette();
        let free = self.sandboxes.busy.is_none();
        if sandbox.state != State::Running {
            return row![
                ui::description(t::SBX_FILES_STOPPED.get()),
                ui::secondary_button(
                    t::SBX_START.get(),
                    (free && sandbox.state != State::Frozen)
                        .then(|| bac(Bac::Do(sandbox.name().to_owned(), Act::Start))),
                ),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
            .wrap()
            .vertical_spacing(metrics::GAP_ICON)
            .into();
        }
        let Some(files) = &page.files else {
            return ui::description(t::SBX_FILES_READING.get()).into();
        };
        let idle = files.copying.is_none();
        let up = (files.dir != "/").then(|| bac(Bac::Dir(parent(&files.dir))));
        let bar = row![
            ui::ellipsis(files.dir.as_str())
                .font(typography::code())
                .size(typography::code_small_size())
                .width(Length::Fill),
            ui::secondary_button(t::SBX_UP.get(), up),
            ui::secondary_button(t::SBX_SEND.get(), idle.then(|| bac(Bac::Send))),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        // Files dragged from Evidence onto the window go into this folder (lot L-33): said
        // under the bar, so the drop is found without being guessed.
        let mut lines =
            column![bar, ui::description(t::SBX_DROP_HINT.get())].spacing(metrics::GAP_ICON);
        match (&files.copying, &files.said) {
            (Some(copying), _) => {
                let said = match copying {
                    Transfer::Send => t::SBX_SENDING.get(),
                    Transfer::Download => t::SBX_DOWNLOADING.get(),
                };
                lines = lines.push(
                    row![ui::spinner(metrics::ICON_SIZE), ui::description(said)]
                        .spacing(metrics::GAP_ICON)
                        .align_y(Alignment::Center),
                );
            }
            (None, Some(Ok(said))) => lines = lines.push(ui::description(said.as_str())),
            (None, Some(Err(failed))) => {
                lines = lines.push(ui::description(failed.as_str()).color(p.salmon_text));
            }
            (None, None) => {}
        }
        let entries = match &files.entries {
            None => {
                return lines
                    .push(
                        row![
                            ui::spinner(metrics::ICON_SIZE),
                            ui::description(t::SBX_FILES_READING.get())
                        ]
                        .spacing(metrics::GAP_ICON)
                        .align_y(Alignment::Center),
                    )
                    .into();
            }
            Some(Err(failed)) => {
                return lines
                    .push(ui::description(failed.as_str()).color(p.salmon_text))
                    .into();
            }
            Some(Ok(entries)) if entries.is_empty() => {
                return lines.push(ui::description(t::SBX_FILES_EMPTY.get())).into();
            }
            Some(Ok(entries)) => entries,
        };
        let mut list = Column::new().spacing(2);
        for (entry, detail) in entries.iter().zip(&files.details).take(SHOWN_ENTRIES) {
            let Some(path) = sandbox_engine::files::inside(&files.dir, &entry.name) else {
                continue;
            };
            let folder = entry.kind == Kind::Folder;
            let glyph = match folder {
                true => sherlock_ui::icon::Icon::Folder,
                false => sherlock_ui::icon::Icon::Document,
            };
            let download = ui::secondary_button(
                t::SBX_DOWNLOAD.get(),
                idle.then(|| bac(Bac::Download(path.clone()))),
            );
            // A folder opens; a file is downloaded, as its button does.
            let open = match folder {
                true => Some(bac(Bac::Dir(path))),
                false => idle.then(|| bac(Bac::Download(path))),
            };
            list = list.push(ui::list_item(
                glyph,
                entry.name.as_str(),
                Some(detail.as_str()),
                Some(download.into()),
                open,
            ));
        }
        if entries.len() > SHOWN_ENTRIES {
            list = list.push(ui::description(t::sbx_files_more(
                entries.len() - SHOWN_ENTRIES,
            )));
        }
        lines.push(list).into()
    }

    /// « Réglages »: the folder and the advanced panel, then « Appliquer » and « Annuler les
    /// changements » once something changed; what is wrong, else what « Appliquer » does.
    fn settings<'a>(&'a self, page: &'a Page, sandbox: &'a Sandbox) -> Element<'a, Message> {
        let p = color::palette();
        let Some(settings) = &page.settings else {
            return ui::description(t::SBX_READING.get()).into();
        };
        let free = self.sandboxes.busy.is_none();
        let changed = *settings != crate::app::Form::of(sandbox);
        let buttons = row![
            ui::primary_button(
                t::SBX_APPLY.get(),
                (free && changed).then(|| bac(Bac::Apply))
            ),
            ui::secondary_button(
                t::SBX_REVERT.get(),
                (free && changed).then(|| bac(Bac::Revert))
            ),
        ]
        .spacing(metrics::GAP_ICON)
        .wrap()
        .vertical_spacing(metrics::GAP_ICON);
        let said = match &settings.failed {
            Some(failed) => ui::description(failed.as_str()).color(p.salmon_text),
            None => ui::description(t::SBX_SETTINGS_LINE.get()),
        };
        // « Appliquer » first: in sight however long the variables are (lot L-28).
        column![
            buttons,
            said,
            folder_line(settings, free),
            advanced(settings, free),
            environment(settings, free),
        ]
        .spacing(metrics::GAP_ICON)
        .into()
    }
}

/// A sandbox's variables, one field each with its « Retirer », « Ajouter une variable »; its
/// start command (lot L-28).
fn environment(form: &crate::app::Form, free: bool) -> Element<'_, Message> {
    let small = |said: &'static str| ui::description(said).size(typography::small_size());
    let mut variables = column![
        ui::body(t::SBX_VARIABLES.get()).font(typography::ui_medium()),
        small(t::SBX_VARIABLES_LINE.get()),
    ]
    .spacing(metrics::GAP_TIGHT);
    for (at, variable) in form.variables.iter().enumerate() {
        let mut input = ui::text_field(t::SBX_VARIABLE.get(), variable, None)
            .font(typography::code())
            .width(Length::Fill);
        if free {
            input = input.on_input(move |v| bac(Bac::Variable(at, v)));
        }
        variables = variables.push(
            row![
                input,
                ui::icon_button(
                    sherlock_ui::icon::Icon::Trash,
                    t::SBX_VARIABLE_REMOVE.get(),
                    free.then(|| bac(Bac::RemoveVariable(at)))
                ),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center),
        );
    }
    let room = form.variables.len() < sandbox_engine::spec::MAX_VARIABLES;
    variables = variables.push(ui::secondary_button(
        t::SBX_VARIABLE_ADD.get(),
        (free && room).then(|| bac(Bac::AddVariable)),
    ));
    let command = column![
        ui::body(t::SBX_COMMAND.get()).font(typography::ui_medium()),
        ui::text_field(
            t::SBX_COMMAND_HINT.get(),
            &form.command,
            free.then_some((|c| bac(Bac::Command(c))) as fn(String) -> Message),
        )
        .font(typography::code()),
        small(t::SBX_COMMAND_LINE.get()),
    ]
    .spacing(metrics::GAP_TIGHT);
    column![variables, command]
        .spacing(metrics::GAP_ROW)
        .max_width(look::FACT_MAX_WIDTH * 1.4)
        .into()
}

/// « Journaux »: what it is, then its last lines in the code font, each its time; the errors
/// in red.
fn logs(page: &Page) -> Element<'_, Message> {
    let p = color::palette();
    let lines = column![ui::description(t::SBX_LOGS_LINE.get()).size(typography::small_size())]
        .spacing(metrics::GAP_ICON);
    let read = match &page.logs {
        None => {
            return lines
                .push(
                    row![
                        ui::spinner(metrics::ICON_SIZE),
                        ui::description(t::SBX_LOGS_READING.get())
                    ]
                    .spacing(metrics::GAP_ICON)
                    .align_y(Alignment::Center),
                )
                .into();
        }
        Some(Err(failed)) => {
            return lines
                .push(ui::description(failed.as_str()).color(p.salmon_text))
                .into();
        }
        Some(Ok(read)) if read.is_empty() => {
            return lines.push(ui::description(t::SBX_LOGS_EMPTY.get())).into();
        }
        Some(Ok(read)) => read,
    };
    let code = |said: &'_ str| {
        iced::widget::text(said.to_owned())
            .font(typography::code())
            .size(typography::code_small_size())
            .line_height(iced::widget::text::LineHeight::Absolute(
                typography::code_line_height().into(),
            ))
    };
    let mut journal = Column::new();
    for line in read {
        let tint = match line.error {
            true => p.salmon_text,
            false => p.text_code,
        };
        journal = journal.push(
            row![
                code(&line.at).color(p.text_tertiary),
                code(&line.text).color(tint).width(Length::Fill),
            ]
            .spacing(metrics::GAP_ICON),
        );
    }
    let (vertical, horizontal) = metrics::CODE_BLOCK_PADDING;
    lines
        .push(
            iced::widget::container(journal)
                .width(Length::Fill)
                .padding([vertical, horizontal])
                .style(theme::code_block),
        )
        .into()
}

/// A fact of the overview: its label, then what it is.
fn fact<'a>(label: &'static str, value: impl Into<Element<'a, Message>>) -> Row<'a, Message> {
    row![
        ui::body(label)
            .font(typography::ui_medium())
            .width(look::FIELD_LABEL_WIDTH),
        iced::widget::container(value)
            .width(Length::Fill)
            .max_width(look::FACT_MAX_WIDTH),
    ]
    .spacing(metrics::GAP_ROW)
    .align_y(Alignment::Start)
}

/// Its published ports, each with « Ouvrir dans le navigateur » while it runs.
fn ports(sandbox: &Sandbox) -> Element<'_, Message> {
    let published: Vec<u16> = sandbox
        .spec
        .ports
        .iter()
        .copied()
        .filter(|port| *port != sandbox_engine::engine::GUEST_PORT)
        .collect();
    if published.is_empty() {
        return ui::body(t::SBX_NO_PORT.get()).into();
    }
    let mut lines = Column::new().spacing(metrics::GAP_TIGHT);
    for inside in published {
        let host = sandbox
            .host_port(inside)
            .filter(|_| sandbox.state == State::Running);
        let shown = match host {
            Some(host) => format!("{inside} → 127.0.0.1:{host}"),
            None => inside.to_string(),
        };
        let mut line = row![
            ui::ellipsis(shown)
                .font(typography::code())
                .size(typography::code_small_size())
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        if let Some(host) = host {
            line = line.push(ui::secondary_button(
                t::SBX_BROWSE.get(),
                Some(bac(Bac::Browse(host))),
            ));
        }
        lines = lines.push(line);
    }
    lines.into()
}

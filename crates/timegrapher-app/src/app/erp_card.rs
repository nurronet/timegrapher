//! The Bench's ERP card, when the ERP is set up. Closed, it is a strip of one
//! or two rows at the top of the Bench: the quick search, the identity picked
//! and its Service Order, who is signed in, Next Position and Send. Show
//! Details opens it as a sidebar down the window's left edge, as the LN
//! station's panel is: the search, the identity's lines, the operator, what
//! the results are sent as, the Positions Test so far (the Positions Test
//! pane's own table, `guided::free_grid`), Next Position and Send. Both show
//! the same identity, search and results as the ERP view (one state).

use super::erp::show_note;
use super::*;
use timegrapher_erp::client::Identity;
use timegrapher_erp::operator;
use timegrapher_erp::payload::PositionResult;

/// How wide the strip's quick search field is.
const SEARCH_W: f32 = 230.0;
/// How wide the quick sign-in's Operator ID and PIN fields are.
const OPERATOR_W: f32 = 120.0;
const PIN_W: f32 = 90.0;
/// How many matches the quick search lists at most.
const MATCHES_SHOWN: usize = 6;
/// How wide the sidebar is: room for the Positions Test table's five
/// columns beside the card's margins.
pub(super) const SIDE_W: f32 = 440.0;

/// What the card's controls asked for.
#[derive(Default)]
struct Asked {
    typed: bool,
    pick: Option<String>,
    send: bool,
    side: bool,
    open_view: bool,
    sign_in: bool,
    next: bool,
}

/// What Next Position does now.
#[derive(Clone, Copy)]
pub(super) enum NextMove {
    /// The guided Positions Test's next step, as its own button does.
    Guided(Position),
    /// The next of the six positions, as picking it on the card does.
    Free(Position),
}

impl NextMove {
    fn position(self) -> Position {
        match self {
            NextMove::Guided(p) | NextMove::Free(p) => p,
        }
    }
}

/// The identity's lines, for the card and the ERP view alike.
pub(super) fn identity_rows(id: &Identity) -> Vec<(&'static str, String)> {
    let status = [&id.lifecycle_status, &id.functional_grade, &id.qa_status]
        .iter()
        .filter_map(|s| s.as_deref())
        .collect::<Vec<_>>()
        .join(" · ");
    let part = id.ln_part.clone().or_else(|| id.item.clone());
    [
        ("Identity", id.identity_id.clone()),
        ("Movement S/N", id.movement_serial.clone()),
        ("Part", part),
        ("Watch Unit", id.current_watch_unit.clone()),
        ("Work Order", id.current_work_order.clone()),
        ("Service Order", id.service_order.clone()),
        ("Status", (!status.is_empty()).then_some(status)),
        ("Recommended", id.recommended_measurement_type.clone()),
    ]
    .into_iter()
    .filter_map(|(label, value)| Some((label, value.filter(|v| !v.is_empty())?)))
    .collect()
}

/// "Send 3 Positions".
fn send_text(n: usize) -> String {
    format!("Send {n} Position{}", if n == 1 { "" } else { "s" })
}

impl TimegrapherApp {
    /// Whether the ERP sidebar is at the window's left: the ERP answering,
    /// the Bench on show and the card opened.
    pub(super) fn erp_side_shown(&self) -> bool {
        self.view == View::Bench && self.erp.live() && self.erp.side_open
    }

    /// The ERP card's strip at the top of the Bench; nothing when the ERP is
    /// not set up, or the card is open as the sidebar.
    pub(super) fn erp_card(&mut self, ui: &mut egui::Ui) {
        if !self.erp.live() || self.erp.side_open {
            return;
        }
        let ctx = ui.ctx().clone();
        let results = self.erp_results_now(&ctx);
        let blocker = self.erp_send_blocker(&results);
        let next = self.erp_next();
        let mut asked = Asked::default();
        watches::panel(ui, |ui| {
            self.erp_strip_row(ui, &results, blocker, next, &mut asked);
            self.erp_card_signin(ui, false, &mut asked);
            self.erp_card_matches(ui, &mut asked);
            show_note(ui, &self.erp.view_note.clone());
            for line in &self.erp.sent {
                ui.label(RichText::new(line).small());
            }
        });
        ui.add_space(6.0);
        self.erp_card_act(&ctx, asked, results, next);
    }

    /// The ERP sidebar down the window's left edge, when it is open. Drawn
    /// before the Bench, which takes the room left.
    pub(super) fn erp_side(&mut self, ctx: &egui::Context, frame: egui::Frame) {
        if !self.erp_side_shown() {
            return;
        }
        egui::SidePanel::left("erp-side")
            .resizable(false)
            .exact_width(SIDE_W)
            .show_separator_line(false)
            .frame(frame)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.erp_side_body(ui));
            });
    }

    /// The sidebar's card, top to bottom.
    fn erp_side_body(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let results = self.erp_results_now(&ctx);
        let blocker = self.erp_send_blocker(&results);
        let next = self.erp_next();
        let mut asked = Asked::default();
        watches::panel(ui, |ui| {
            self.erp_side_head(ui, &mut asked);
            self.erp_search_field(ui, ui.available_width(), &mut asked);
            self.erp_card_matches(ui, &mut asked);
            ui.separator();
            self.erp_side_identity(ui);
            ui.separator();
            self.erp_who(ui);
            self.erp_card_signin(ui, true, &mut asked);
            ui.separator();
            self.erp.choices(ui, "side");
            ui.separator();
            self.erp_side_positions(ui, &ctx);
            ui.add_space(6.0);
            self.erp_side_actions(ui, &results, blocker, next, &mut asked);
            show_note(ui, &self.erp.view_note.clone());
            for line in &self.erp.sent {
                ui.label(RichText::new(line).small());
            }
        });
        self.erp_card_act(&ctx, asked, results, next);
    }

    /// Does what the strip's or the sidebar's controls asked for.
    fn erp_card_act(
        &mut self,
        ctx: &egui::Context,
        asked: Asked,
        results: Vec<PositionResult>,
        next: Result<NextMove, &'static str>,
    ) {
        if asked.typed {
            self.erp.typed_at = Some(std::time::Instant::now());
            self.erp.search_open = true;
        }
        if let Some(id) = asked.pick.filter(|_| !self.erp.busy()) {
            self.erp.look_up(ctx, id);
        }
        if asked.side {
            self.erp.side_open = !self.erp.side_open;
        }
        if asked.open_view {
            self.view = View::Erp;
        }
        if asked.sign_in {
            self.erp.sign_in(ctx);
        }
        if asked.next {
            if let Ok(m) = next {
                self.erp_next_position(m);
            }
        }
        if asked.send {
            self.erp_send_now(ctx, results);
        }
    }

    /// Where Next Position goes now, or why it cannot. In a guided Positions
    /// Test it is the test's next step, once this one is measured; otherwise
    /// it is the next of the six positions, in the test's order, while
    /// listening.
    pub(super) fn erp_next(&mut self) -> Result<NextMove, &'static str> {
        let now = self.live.as_ref().map(|l| l.duration_s());
        let running = self.running();
        if let Some(test) = self.guided.as_mut().filter(|_| running) {
            if test.kind == guided::Kind::Complication {
                return Err("The Complication Test stays in one position");
            }
            let Some(now) = now else {
                return Err("Listen first");
            };
            return match test.tick(now) {
                guided::Phase::Turn => match test.next_position() {
                    Some(p) => Ok(NextMove::Guided(p)),
                    None => Err("That was the last position: the test ends by itself"),
                },
                guided::Phase::Paused => Err("Resume the test first"),
                guided::Phase::Finished => Err("The test has ended"),
                _ => Err("Wait until this position has been measured"),
            };
        }
        if !running {
            return Err("Listen first: Next Position moves the watch on as it is measured");
        }
        let at = guided::ORDER.iter().position(|&p| p == self.position);
        match at {
            Some(i) if i + 1 == guided::ORDER.len() => {
                Err("Crown Right is the last of the six: send the results")
            }
            Some(i) => Ok(NextMove::Free(guided::ORDER[i + 1])),
            None => Ok(NextMove::Free(guided::ORDER[0])),
        }
    }

    /// Next Position pressed: the guided test's next step, or the position
    /// picked as on the card.
    fn erp_next_position(&mut self, m: NextMove) {
        match m {
            NextMove::Guided(_) => {
                if let Some(now) = self.live.as_ref().map(|l| l.duration_s()) {
                    self.apply_guided_action(guided::Action::Next, now);
                }
            }
            NextMove::Free(p) => self.change_position(p),
        }
    }

    /// The Next Position button, `w` wide (0 for its own width).
    fn erp_next_button(
        &self,
        ui: &mut egui::Ui,
        next: Result<NextMove, &'static str>,
        w: f32,
        asked: &mut Asked,
    ) {
        let text = match next {
            Ok(m) => format!("Next Position: {}", m.position().code()),
            Err(_) => "Next Position".to_string(),
        };
        let hint = match next {
            Ok(m) => format!(
                "Turn the watch {} and measure it there",
                m.position().name().to_lowercase()
            ),
            Err(_) => String::new(),
        };
        let button = theme::secondary(ui, &text);
        let r = if w > 0.0 {
            ui.add_enabled_ui(next.is_ok(), |ui| {
                ui.add_sized([w, theme::CONTROL_H], button)
            })
            .inner
        } else {
            ui.add_enabled(next.is_ok(), button)
        };
        if r.on_hover_text(hint)
            .on_disabled_hover_text(next.err().unwrap_or(""))
            .clicked()
        {
            asked.next = true;
        }
    }

    /// The quick search field, `w` wide.
    fn erp_search_field(&mut self, ui: &mut egui::Ui, w: f32, asked: &mut Asked) {
        let field = ui
            .add(
                egui::TextEdit::singleline(&mut self.erp.query)
                    .hint_text("Quick search the ERP")
                    .desired_width(w),
            )
            .on_hover_text(
                "Find a movement or watch by serial, label, part, work order or Service Order",
            );
        asked.typed |= field.changed();
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if enter && self.erp.search_open {
            asked.pick = self.erp.results.first().and_then(|r| r.identity_id.clone());
        }
        if field.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.erp.search_open = false;
        }
    }

    /// Who the ERP vouches for, in a word.
    fn erp_who(&self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        let who = match (&self.erp.operator, self.erp.signed_in()) {
            (Some(o), true) => format!("Signed in: {}", o.operator_name),
            (Some(_), false) => "Sign-in ended".to_string(),
            (None, _) => "Not signed in".to_string(),
        };
        ui.label(RichText::new(who).small().color(pal.text_secondary))
            .on_hover_text("The operator the ERP vouches for");
    }

    /// The strip's one row: the name, the quick search, the identity and its
    /// Service Order in a few words, who is signed in, and at the right Show
    /// Details, the ERP view, Send and Next Position.
    fn erp_strip_row(
        &mut self,
        ui: &mut egui::Ui,
        results: &[PositionResult],
        blocker: Option<&'static str>,
        next: Result<NextMove, &'static str>,
        asked: &mut Asked,
    ) {
        let pal = theme::pal(ui);
        ui.horizontal(|ui| {
            ui.label(RichText::new("ERP").font(theme::semibold(13.0)));
            self.erp_search_field(ui, SEARCH_W, asked);
            if self.erp.busy() {
                ui.spinner();
            }
            if let Some(id) = &self.erp.picked {
                let name = id.identity_id.as_deref().unwrap_or("");
                let part = id.ln_part.as_deref().or(id.item.as_deref()).unwrap_or("");
                ui.label(RichText::new(format!("{name}  {part}")).strong());
                if let Some(order) = id.service_order.as_deref().filter(|o| !o.is_empty()) {
                    ui.label(RichText::new(order).color(pal.text_secondary))
                        .on_hover_text("The Service Order these results are filed on");
                }
            }
            self.erp_who(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(theme::secondary(ui, "Show Details"))
                    .on_hover_text("Open the ERP card down the left edge, with every detail")
                    .clicked()
                {
                    asked.side = true;
                }
                if ui
                    .add(theme::secondary(ui, "ERP View"))
                    .on_hover_text("The ERP's own view: search results, the note, what to send")
                    .clicked()
                {
                    asked.open_view = true;
                }
                if ui
                    .add_enabled(
                        blocker.is_none(),
                        theme::primary(ui, &send_text(results.len())),
                    )
                    .on_hover_text("Sign each position and send it to the ERP")
                    .on_disabled_hover_text(blocker.unwrap_or(""))
                    .clicked()
                {
                    asked.send = true;
                }
                self.erp_next_button(ui, next, 0.0, asked);
            });
        });
    }

    /// The sidebar's head: its name, and Hide Details to fold it back to
    /// the strip.
    fn erp_side_head(&mut self, ui: &mut egui::Ui, asked: &mut Asked) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("ERP").font(theme::semibold(15.0)));
            if self.erp.busy() {
                ui.spinner();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(theme::secondary(ui, "Hide Details"))
                    .on_hover_text("Fold the ERP card back to its strip at the top of the Bench")
                    .clicked()
                {
                    asked.side = true;
                }
            });
        });
    }

    /// The identity's lines, label over value width by side, or how to pick
    /// one.
    fn erp_side_identity(&self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        let Some(id) = self.erp.picked.as_ref() else {
            ui.label(
                RichText::new("Search above to pick the watch being measured.")
                    .small()
                    .color(pal.text_secondary),
            );
            return;
        };
        egui::Grid::new("erp-side-identity")
            .num_columns(2)
            .spacing(Vec2::new(12.0, 4.0))
            .show(ui, |ui| {
                for (label, value) in identity_rows(id) {
                    ui.label(RichText::new(label).color(pal.text_secondary));
                    ui.label(value);
                    ui.end_row();
                }
            });
    }

    /// The position the watch is in, and the Positions Test table so far.
    fn erp_side_positions(&self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let pal = theme::pal(ui);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Positions").strong());
            ui.label(
                RichText::new(format!("Now: {}", self.position.name()))
                    .small()
                    .color(pal.text_secondary),
            );
        });
        match self.free_table_shown(ctx) {
            Some(t) => guided::free_list(ui, &t),
            None => {
                ui.label(
                    RichText::new("The Positions Test on the Bench shows here.")
                        .small()
                        .color(pal.text_secondary),
                );
            }
        }
    }

    /// Next Position, Send and the ERP view, each the sidebar's width.
    fn erp_side_actions(
        &self,
        ui: &mut egui::Ui,
        results: &[PositionResult],
        blocker: Option<&'static str>,
        next: Result<NextMove, &'static str>,
        asked: &mut Asked,
    ) {
        let w = ui.available_width();
        self.erp_next_button(ui, next, w, asked);
        let send = ui
            .add_enabled_ui(blocker.is_none(), |ui| {
                ui.add_sized(
                    [w, theme::CONTROL_H],
                    theme::primary(ui, &send_text(results.len())),
                )
            })
            .inner;
        if send
            .on_hover_text("Sign each position and send it to the ERP")
            .on_disabled_hover_text(blocker.unwrap_or(""))
            .clicked()
        {
            asked.send = true;
        }
        if ui
            .add_sized([w, theme::CONTROL_H], theme::secondary(ui, "ERP View"))
            .on_hover_text("The ERP's own view: search results, the note, what to send")
            .clicked()
        {
            asked.open_view = true;
        }
    }

    /// A quick sign-in while nobody is signed in: the Operator ID and PIN,
    /// and Sign In; under the strip's row, or `stacked` in the sidebar with
    /// its words above the fields. Enter in the PIN field signs in too.
    fn erp_card_signin(&mut self, ui: &mut egui::Ui, stacked: bool, asked: &mut Asked) {
        if self.erp.signed_in() {
            return;
        }
        let pal = theme::pal(ui);
        let ready = !self.erp.busy();
        let id_ok = !operator::clean_operator_id(&self.erp.operator_id).is_empty();
        let pin_ok = operator::pin_format_ok(&self.erp.pin);
        let words = if self.erp.operator.is_some() {
            "Sign-in ended. Sign in again:"
        } else {
            "Sign in so the ERP attests your results:"
        };
        let words = RichText::new(words).small().color(pal.text_secondary);
        if stacked {
            ui.label(words.clone());
        }
        ui.horizontal(|ui| {
            if !stacked {
                ui.label(words);
            }
            ui.add_sized(
                [OPERATOR_W, theme::CONTROL_H],
                egui::TextEdit::singleline(&mut self.erp.operator_id).hint_text("Operator ID"),
            );
            let pin = ui.add_sized(
                [PIN_W, theme::CONTROL_H],
                egui::TextEdit::singleline(&mut *self.erp.pin)
                    .password(true)
                    .hint_text("PIN"),
            );
            let can = ready && id_ok && pin_ok;
            let why = if !id_ok {
                "Type the Operator ID"
            } else if !pin_ok {
                "The PIN is 6 to 8 digits"
            } else {
                "The ERP is answering"
            };
            let clicked = ui
                .add_enabled(can, theme::primary(ui, "Sign In"))
                .on_hover_text("Sign in so the ERP can attest your results")
                .on_disabled_hover_text(why)
                .clicked();
            let enter = pin.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            asked.sign_in |= can && (clicked || enter);
        });
        show_note(ui, &self.erp.operator_note.clone());
    }

    /// The quick search's matches, under the field while it is open.
    fn erp_card_matches(&mut self, ui: &mut egui::Ui, asked: &mut Asked) {
        if !self.erp.search_open || self.erp.results.is_empty() {
            return;
        }
        for item in self.erp.results.iter().take(MATCHES_SHOWN) {
            let id = item.identity_id.clone().unwrap_or_default();
            let text = item.display.clone().unwrap_or_else(|| id.clone());
            if ui.selectable_label(false, text).clicked() {
                asked.pick = Some(id);
            }
        }
    }
}

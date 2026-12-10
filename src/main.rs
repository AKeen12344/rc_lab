mod model;
mod netlist;
mod pages;
mod plot;
mod practice;
mod qspice;
mod registry;
pub use rc_filter_lab::schematic;
mod simulator;
mod ui;

use iced::{window, Element, Size, Subscription, Task, Theme};
use model::units::VoltageKind;
use pages::calc_page::SimUi;
use pages::{
    color_practice_page, colorcode_page, home_page as home, set_page as set,
    worksheet_page as worksheet,
};
use registry::{CalcId, CalcMessage, Calculators, Effect, WorksheetId, Worksheets};
use std::time::{Duration, Instant};
use ui::MAX_STEP;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Landing,
    CalculateMenu,
    Calculate(CalcId),
    CalculateColor,
    PracticeMenu,
    Practice(WorksheetId),
    PracticeColor,
    PracticeSet,
    Quiz,
}

#[derive(Debug, Clone)]
pub enum Message {
    Navigate(Page),
    Back,
    BackToMenu,
    Calc(CalcMessage),
    Practice(WorksheetId, worksheet::Msg),
    PracticeColor(color_practice_page::Msg),
    Set(set::Msg),
    ColorCalc(colorcode_page::Msg),
    Tick(Instant),
    Theme(Theme),
    QspiceClicked,
    /// The input guide window on the calculator pages.
    GuideOpen,
    GuideClose,
}

pub struct App {
    page: Page,
    calcs: Calculators,
    practice: Worksheets,
    color_practice_page: color_practice_page::State,
    set: set::State,
    color_calc: colorcode_page::State,
    voltage_kind: VoltageKind,
    guide_open: bool,
    refine_step: u8,
    last_tick: Instant,
    pub theme: Theme,
    pub qspice: Option<std::path::PathBuf>,
    /// The running QSPICE link, once something has been simulated.
    sim: Option<simulator::Session>,
    /// A message about QSPICE from the app itself (nothing to simulate, no QSPICE, ...).
    sim_note: String,
    last_sim_poll: Instant,
}

impl Default for App {
    fn default() -> Self {
        Self {
            page: Page::Landing,
            calcs: Calculators::default(),
            practice: Worksheets::default(),
            color_practice_page: color_practice_page::State::new(),
            set: set::State::new(),
            color_calc: colorcode_page::State::new(),
            voltage_kind: VoltageKind::Rms,
            guide_open: false,
            refine_step: 0,
            last_tick: Instant::now(),
            theme: Theme::Dark,
            qspice: qspice::detect(),
            sim: None,
            sim_note: String::new(),
            last_sim_poll: Instant::now(),
        }
    }
}

impl App {
    fn restart_refine(&mut self) {
        self.refine_step = 0;
        self.last_tick = Instant::now();
    }

    /// Run a netlist in QSPICE, starting the link on first use.
    fn simulate(&mut self, netlist: Result<String, String>) {
        self.sim_note.clear();
        let result = netlist.and_then(|netlist| {
            let exe = self.qspice.clone().ok_or("QSPICE was not found.")?;
            if self.sim.is_none() {
                self.sim = Some(simulator::open(&exe)?);
            }
            match self.sim.as_mut() {
                Some(sim) => sim.run(netlist),
                None => Ok(()),
            }
        });
        if let Err(e) = result {
            self.sim_note = e;
        }
    }

    /// Whether the QSPICE buttons can work, and what to say under them.
    fn sim_ui(&self) -> SimUi<'_> {
        let status = match (&self.sim, self.sim_note.is_empty()) {
            (_, false) => self.sim_note.as_str(),
            (Some(s), true) => s.status(),
            (None, true) => "",
        };
        SimUi {
            available: cfg!(windows) && self.qspice.is_some(),
            status,
        }
    }
}

fn main() -> iced::Result {
    #[cfg(windows)]
    if std::env::var_os("WGPU_BACKEND").is_none() {
        unsafe { std::env::set_var("WGPU_BACKEND", "dx12") };
    }

    iced::application(App::default, update, view)
        .title("RC Filter Lab")
        .theme(|app: &App| app.theme.clone())
        .subscription(subscription)
        .window(window::Settings {
            size: Size::new(1200.0, 760.0),
            min_size: Some(Size::new(900.0, 600.0)),
            ..window::Settings::default()
        })
        .run()
}

fn update(app: &mut App, message: Message) -> Task<Message> {
    match message {
        Message::Navigate(page) => {
            app.page = page;
            app.guide_open = false;
            app.restart_refine();
        }
        Message::Back => {
            app.page = Page::Landing;
            app.guide_open = false;
        }
        Message::BackToMenu => update_back_to_menu(app),
        Message::GuideOpen => app.guide_open = true,
        Message::GuideClose => app.guide_open = false,
        Message::Calc(m) => match app.calcs.update(m) {
            Effect::None => {}
            // The curve moved, so the plot should re-sharpen.
            Effect::CurveChanged => app.restart_refine(),
            Effect::Simulate(netlist) => app.simulate(netlist),
            Effect::Back => update_back_to_menu(app),
            Effect::OpenGuide => app.guide_open = true,
            Effect::VoltageKind(kind) => {
                app.voltage_kind = kind;
                app.calcs.set_voltage_kind(kind);
            }
        },
        Message::Practice(id, m) => match m {
            worksheet::Msg::Back => app.page = Page::PracticeMenu,
            m => app.practice.get_mut(id).update(m),
        },
        Message::PracticeColor(color_practice_page::Msg::Back) => app.page = Page::PracticeMenu,
        Message::PracticeColor(m) => app.color_practice_page.update(m),
        Message::Set(set::Msg::Back) => app.page = Page::PracticeMenu,
        Message::Set(m) => return app.set.update(m).map(Message::Set),
        Message::ColorCalc(colorcode_page::Msg::Back) => update_back_to_menu(app),
        Message::ColorCalc(m) => app.color_calc.update(m),
        Message::Tick(now) => {
            if let Some(sim) = app.sim.as_mut() {
                if now.saturating_duration_since(app.last_sim_poll) >= Duration::from_millis(100) {
                    sim.poll();
                    app.last_sim_poll = now;
                }
            }
            if app.refine_step < MAX_STEP
                && now.saturating_duration_since(app.last_tick) >= Duration::from_millis(55)
            {
                app.refine_step += 1;
                app.last_tick = now;
            }
        }
        Message::Theme(t) => app.theme = t,
        Message::QspiceClicked => {
            app.qspice = qspice::detect(); // re-check, in case it was just installed
            if app.qspice.is_none() {
                qspice::open_download();
            }
        }
    }
    Task::none()
}

fn update_back_to_menu(app: &mut App) {
    app.page = Page::CalculateMenu;
    app.guide_open = false;
}

fn subscription(app: &App) -> Subscription<Message> {
    let plotting = matches!(app.page, Page::Calculate(_));
    if app.sim.is_some() || (plotting && app.refine_step < MAX_STEP) {
        iced::window::frames().map(Message::Tick)
    } else {
        Subscription::none()
    }
}

fn view(app: &App) -> Element<'_, Message> {
    let (theme, step, sim) = (&app.theme, app.refine_step, app.sim_ui());
    let page = match app.page {
        Page::Landing => home::landing_page(app),
        Page::CalculateMenu => home::calculate_menu_page(),
        Page::Calculate(id) => app.calcs.view(id, theme, step, sim).map(Message::Calc),
        Page::CalculateColor => colorcode_page::view(&app.color_calc).map(Message::ColorCalc),
        Page::PracticeMenu => home::practice_menu_page(),
        Page::Practice(id) => {
            worksheet::view(app.practice.get(id), theme).map(move |m| Message::Practice(id, m))
        }
        Page::PracticeColor => {
            color_practice_page::view(&app.color_practice_page).map(Message::PracticeColor)
        }
        Page::PracticeSet => set::view(&app.set, theme).map(Message::Set),
        Page::Quiz => home::placeholder_page(
            "Quiz",
            "Quiz mode will be added here.",
            "Back to home",
            Message::Back,
        ),
    };

    // The guide is a window over the calculator pages only; practice has none.
    let on_calculator = matches!(app.page, Page::Calculate(_));
    if app.guide_open && on_calculator {
        ui::modal(
            page,
            pages::guide_page::window(Message::GuideClose),
            Message::GuideClose,
        )
    } else {
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guide_opens_closes_and_closes_when_leaving_the_page() {
        let mut app = App {
            page: Page::Calculate(CalcId::Rc),
            ..App::default()
        };
        let _ = update(&mut app, Message::GuideOpen);
        assert!(app.guide_open);
        let _ = update(&mut app, Message::GuideClose);
        assert!(!app.guide_open);
        let _ = update(&mut app, Message::GuideOpen);
        let _ = update(&mut app, Message::BackToMenu);
        assert!(!app.guide_open);
    }
}

#[cfg(test)]
mod simulate_tests {
    use super::*;

    #[test]
    fn simulating_without_qspice_says_so_instead_of_failing() {
        let mut app = App {
            qspice: None,
            ..App::default()
        };
        let netlist = app.calcs.netlist(CalcId::Rc, netlist::Analysis::Ac);
        assert!(netlist.is_ok());
        app.simulate(netlist);
        assert_eq!(app.sim_ui().status, "QSPICE was not found.");
        assert!(app.sim.is_none());
    }

    #[test]
    fn a_bad_input_is_reported_as_the_reason_nothing_ran() {
        use pages::calc_page::CalcMsg;
        let mut app = App::default();
        let _ = update(
            &mut app,
            Message::Calc(CalcMessage::Rc(CalcMsg::Field(2, "abc".into()))),
        );
        let _ = update(
            &mut app,
            Message::Calc(CalcMessage::Rc(CalcMsg::Simulate(netlist::Analysis::Ac))),
        );
        assert_eq!(app.sim_ui().status, "Resistance must be a valid number");
    }

    #[test]
    fn back_buttons_lead_where_they_say() {
        let mut app = App {
            page: Page::Practice(WorksheetId::Rc),
            ..App::default()
        };
        let _ = update(
            &mut app,
            Message::Practice(WorksheetId::Rc, worksheet::Msg::Back),
        );
        assert_eq!(app.page, Page::PracticeMenu);
        app.page = Page::Calculate(CalcId::Lcr);
        let _ = update(
            &mut app,
            Message::Calc(CalcMessage::Lcr(pages::calc_page::CalcMsg::Back)),
        );
        assert_eq!(app.page, Page::CalculateMenu);
    }

    #[test]
    fn one_voltage_unit_drives_every_calculator() {
        let mut app = App::default();
        let _ = update(
            &mut app,
            Message::Calc(CalcMessage::Rl(pages::calc_page::CalcMsg::VoltageKind(
                VoltageKind::Peak,
            ))),
        );
        assert_eq!(app.voltage_kind, VoltageKind::Peak);
    }
}

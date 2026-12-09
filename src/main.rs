mod model;
mod netlist;
mod pages;
mod plot;
mod practice;
mod qspice;
pub use rc_filter_lab::schematic;
mod simulator;
mod ui;

use iced::{window, Element, Size, Subscription, Task, Theme};
use model::{lcr::LcrOutput, rc::RcOutput, rl::RlOutput, units::VoltageKind};
use pages::calc_page::{self as calc, CalcMsg, Fixed, SimUi};
use pages::{
    color_practice_page, colorcode_page, coupled_page, home_page as home, lcr_page, rc_page,
    rl_page, set_page as set, worksheet_page as worksheet,
};
use std::time::{Duration, Instant};
use ui::MAX_STEP;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Landing,
    CalculateMenu,
    Calculate,
    CalculateLcr,
    CalculateRl,
    CalculateCoupled,
    CalculateColor,
    PracticeMenu,
    PracticeRc,
    PracticeRl,
    PracticeLcr,
    PracticeCoupled,
    PracticeColor,
    PracticeSet,
    Quiz,
}

#[derive(Debug, Clone)]
pub enum Message {
    Navigate(Page),
    Back,
    BackToMenu,
    Rc(CalcMsg<RcOutput>),
    Lcr(CalcMsg<LcrOutput>),
    Rl(CalcMsg<RlOutput>),
    Coupled(CalcMsg<Fixed>),
    PracticeRc(worksheet::Msg),
    PracticeRl(worksheet::Msg),
    PracticeLcr(worksheet::Msg),
    PracticeCoupled(worksheet::Msg),
    PracticeColor(color_practice_page::Msg),
    Set(set::Msg),
    ColorCalc(colorcode_page::Msg),
    VoltageKind(VoltageKind),
    Tick(Instant),
    Theme(Theme),
    QspiceClicked,
    /// The input guide window on the calculator pages.
    GuideOpen,
    GuideClose,
}

pub struct App {
    page: Page,
    rc: rc_page::State,
    lcr: lcr_page::State,
    rl: rl_page::State,
    coupled: coupled_page::State,
    practice_rc: worksheet::State,
    practice_rl: worksheet::State,
    practice_lcr: worksheet::State,
    practice_coupled: worksheet::State,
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
            rc: rc_page::State::new(),
            lcr: lcr_page::State::new(),
            rl: rl_page::State::new(),
            coupled: coupled_page::State::new(),
            practice_rc: worksheet::State::new(practice::rc_problem::generate, Message::PracticeRc),
            practice_rl: worksheet::State::new(practice::rl_problem::generate, Message::PracticeRl),
            practice_lcr: worksheet::State::new(
                practice::lcr_problem::generate,
                Message::PracticeLcr,
            ),
            practice_coupled: worksheet::State::new(
                practice::coupled_problem::generate,
                Message::PracticeCoupled,
            ),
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
        Message::BackToMenu => {
            app.page = Page::CalculateMenu;
            app.guide_open = false;
        }
        Message::GuideOpen => app.guide_open = true,
        Message::GuideClose => app.guide_open = false,
        Message::Rc(CalcMsg::Simulate(a)) => {
            let netlist = app.rc.netlist(a);
            app.simulate(netlist);
        }
        Message::Rl(CalcMsg::Simulate(a)) => {
            let netlist = app.rl.netlist(a);
            app.simulate(netlist);
        }
        Message::Lcr(CalcMsg::Simulate(a)) => {
            let netlist = app.lcr.netlist(a);
            app.simulate(netlist);
        }
        Message::Coupled(CalcMsg::Simulate(a)) => {
            let netlist = app.coupled.netlist(a);
            app.simulate(netlist);
        }
        // `update` reports whether the curve moved, so the plot should re-sharpen.
        Message::Rc(m) => {
            if app.rc.update(m) {
                app.restart_refine();
            }
        }
        Message::Lcr(m) => {
            if app.lcr.update(m) {
                app.restart_refine();
            }
        }
        Message::Rl(m) => {
            if app.rl.update(m) {
                app.restart_refine();
            }
        }
        Message::Coupled(m) => {
            if app.coupled.update(m) {
                app.restart_refine();
            }
        }
        Message::PracticeRc(m) => app.practice_rc.update(m),
        Message::PracticeRl(m) => app.practice_rl.update(m),
        Message::PracticeLcr(m) => app.practice_lcr.update(m),
        Message::PracticeCoupled(m) => app.practice_coupled.update(m),
        Message::PracticeColor(m) => app.color_practice_page.update(m),
        Message::Set(m) => return app.set.update(m),
        Message::ColorCalc(m) => app.color_calc.update(m),
        Message::VoltageKind(kind) => {
            app.voltage_kind = kind;
            app.rc.set_voltage_kind(kind);
            app.lcr.set_voltage_kind(kind);
            app.rl.set_voltage_kind(kind);
            app.coupled.set_voltage_kind(kind);
        }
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

fn subscription(app: &App) -> Subscription<Message> {
    let plotting = matches!(
        app.page,
        Page::Calculate | Page::CalculateLcr | Page::CalculateCoupled | Page::CalculateRl
    );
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
        Page::Calculate => calc::view(&app.rc, theme, step, sim),
        Page::CalculateRl => calc::view(&app.rl, theme, step, sim),
        Page::CalculateLcr => calc::view(&app.lcr, theme, step, sim),
        Page::CalculateCoupled => calc::view(&app.coupled, theme, step, sim),
        Page::CalculateColor => colorcode_page::view(&app.color_calc),
        Page::PracticeMenu => home::practice_menu_page(),
        Page::PracticeRc => worksheet::view(&app.practice_rc, theme),
        Page::PracticeRl => worksheet::view(&app.practice_rl, theme),
        Page::PracticeLcr => worksheet::view(&app.practice_lcr, theme),
        Page::PracticeCoupled => worksheet::view(&app.practice_coupled, theme),
        Page::PracticeColor => color_practice_page::view(&app.color_practice_page),
        Page::PracticeSet => set::view(&app.set, theme),
        Page::Quiz => home::placeholder_page(
            "Quiz",
            "Quiz mode will be added here.",
            "Back to home",
            Message::Back,
        ),
    };

    // The guide is a window over the calculator pages only; practice has none.
    let on_calculator = matches!(
        app.page,
        Page::Calculate | Page::CalculateRl | Page::CalculateLcr | Page::CalculateCoupled
    );
    if app.guide_open && on_calculator {
        ui::modal(page, pages::guide_page::window(), Message::GuideClose)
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
            page: Page::Calculate,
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
        let netlist = app.rc.netlist(netlist::Analysis::Ac);
        assert!(netlist.is_ok());
        app.simulate(netlist);
        assert_eq!(app.sim_ui().status, "QSPICE was not found.");
        assert!(app.sim.is_none());
    }

    #[test]
    fn a_bad_input_is_reported_as_the_reason_nothing_ran() {
        let mut app = App::default();
        let _ = update(&mut app, Message::Rc(CalcMsg::Field(2, "abc".into())));
        let _ = update(
            &mut app,
            Message::Rc(CalcMsg::Simulate(netlist::Analysis::Ac)),
        );
        assert_eq!(app.sim_ui().status, "Resistance must be a valid number");
    }

    #[test]
    fn every_page_builds_a_netlist_for_both_analyses() {
        let app = App::default();
        for a in [netlist::Analysis::Ac, netlist::Analysis::Transient] {
            for n in [
                app.rc.netlist(a),
                app.rl.netlist(a),
                app.lcr.netlist(a),
                app.coupled.netlist(a),
            ] {
                let n = n.unwrap();
                assert!(n.contains(".plot v(Vout)") && n.ends_with(".end\n"));
            }
        }
    }
}

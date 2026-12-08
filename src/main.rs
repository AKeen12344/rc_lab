mod calculator;
mod colorcode;
mod coupled;
mod lcr;
mod pages;
mod plot;
mod practice;
mod qspice;
mod rl;
mod schematic;
// QSPICE bridge transport: written and self-contained, but nothing calls it yet.
#[allow(dead_code)]
mod simulator;
mod ui;
mod units;

use calculator::RcOutput;
use iced::{window, Element, Size, Subscription, Task, Theme};
use lcr::LcrOutput;
use pages::calc::{self, CalcMsg, Fixed};
use pages::{
    colorcode as colorcode_page, coupled as coupled_page, home, lcr as lcr_page,
    practice_color, rc as rc_page, rl as rl_page, set, worksheet,
};
use rl::RlOutput;
use std::time::{Duration, Instant};
use ui::MAX_STEP;
use units::VoltageKind;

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
    PracticeColor(practice_color::Msg),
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
    practice_color: practice_color::State,
    set: set::State,
    color_calc: colorcode_page::State,
    voltage_kind: VoltageKind,
    guide_open: bool,
    refine_step: u8,
    last_tick: Instant,
    pub theme: Theme,
    pub qspice: Option<std::path::PathBuf>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            page: Page::Landing,
            rc: rc_page::State::new(),
            lcr: lcr_page::State::new(),
            rl: rl_page::State::new(),
            coupled: coupled_page::State::new(),
            practice_rc: worksheet::State::new(practice::rc::generate, Message::PracticeRc),
            practice_rl: worksheet::State::new(practice::rl::generate, Message::PracticeRl),
            practice_lcr: worksheet::State::new(practice::lcr::generate, Message::PracticeLcr),
            practice_coupled: worksheet::State::new(
                practice::coupled::generate,
                Message::PracticeCoupled,
            ),
            practice_color: practice_color::State::new(),
            set: set::State::new(),
            color_calc: colorcode_page::State::new(),
            voltage_kind: VoltageKind::Rms,
            guide_open: false,
            refine_step: 0,
            last_tick: Instant::now(),
            theme: Theme::Dark,
            qspice: qspice::detect(),
        }
    }
}

impl App {
    fn restart_refine(&mut self) {
        self.refine_step = 0;
        self.last_tick = Instant::now();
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
        Message::PracticeColor(m) => app.practice_color.update(m),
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
    if plotting && app.refine_step < MAX_STEP {
        iced::window::frames().map(Message::Tick)
    } else {
        Subscription::none()
    }
}

fn view(app: &App) -> Element<'_, Message> {
    let (theme, step) = (&app.theme, app.refine_step);
    let page = match app.page {
        Page::Landing => home::landing_page(app),
        Page::CalculateMenu => home::calculate_menu_page(),
        Page::Calculate => calc::view(&app.rc, theme, step),
        Page::CalculateRl => calc::view(&app.rl, theme, step),
        Page::CalculateLcr => calc::view(&app.lcr, theme, step),
        Page::CalculateCoupled => calc::view(&app.coupled, theme, step),
        Page::CalculateColor => colorcode_page::view(&app.color_calc),
        Page::PracticeMenu => home::practice_menu_page(),
        Page::PracticeRc => worksheet::view(&app.practice_rc, theme),
        Page::PracticeRl => worksheet::view(&app.practice_rl, theme),
        Page::PracticeLcr => worksheet::view(&app.practice_lcr, theme),
        Page::PracticeCoupled => worksheet::view(&app.practice_coupled, theme),
        Page::PracticeColor => practice_color::view(&app.practice_color),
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
        ui::modal(page, pages::guide::window(), Message::GuideClose)
    } else {
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guide_opens_closes_and_closes_when_leaving_the_page() {
        let mut app = App::default();
        app.page = Page::Calculate;
        let _ = update(&mut app, Message::GuideOpen);
        assert!(app.guide_open);
        let _ = update(&mut app, Message::GuideClose);
        assert!(!app.guide_open);
        let _ = update(&mut app, Message::GuideOpen);
        let _ = update(&mut app, Message::BackToMenu);
        assert!(!app.guide_open);
    }
}

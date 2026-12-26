mod netlist;
mod pages;
mod plot;
mod qspice;
mod registry;
pub use rc_filter_lab::{drawings, model, practice, schematic};
mod simulator;
mod single_instance;
mod ui;

use iced::{window, Element, Size, Subscription, Task, Theme};
use model::units::VoltageKind;
use pages::calc_page::SimUi;
use pages::{
    color_practice_page, colorcode_page, home_page as home, quiz_page, set_page as set,
    worksheet_page as worksheet,
};
use registry::{CalcId, CalcMessage, Calculators, Effect, WorksheetId, Worksheets};
use simulator::netlister::{Netlisted, SimJob};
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
    Sets,
    Quiz,
}

impl Page {
    /// The calculators and problem sets (which can export an answer key), all locked while a
    /// quiz is being answered.
    fn is_calculate(self) -> bool {
        matches!(
            self,
            Page::CalculateMenu | Page::Calculate(_) | Page::CalculateColor | Page::Sets
        )
    }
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
    Quiz(quiz_page::Msg),
    /// One second of the quiz clock.
    QuizTick(Instant),
    Tick(Instant),
    Theme(Theme),
    QspiceClicked,
    /// The rolled .qsch was saved to this path, or the reason it was not.
    Rolled(Result<Option<String>, String>),
    /// The netlist for a simulate button is ready.
    Netlisted(Netlisted),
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
    quiz: quiz_page::State,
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
    /// Who made the last netlist.
    netlist_note: String,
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
            quiz: quiz_page::State::new(),
            voltage_kind: VoltageKind::Rms,
            guide_open: false,
            refine_step: 0,
            last_tick: Instant::now(),
            theme: Theme::Dark,
            qspice: qspice::detect(),
            sim: None,
            sim_note: String::new(),
            netlist_note: String::new(),
            last_sim_poll: Instant::now(),
        }
    }
}

impl App {
    /// The Calculate pages cannot be opened while a quiz is being answered.
    fn calculate_locked(&self) -> bool {
        self.quiz.is_running()
    }

    fn restart_refine(&mut self) {
        self.refine_step = 0;
        self.last_tick = Instant::now();
    }

    /// Netlist the job off the UI thread; [`Message::Netlisted`] then runs it.
    fn simulate(&mut self, job: Result<SimJob, String>) -> Task<Message> {
        self.sim_note.clear();
        self.netlist_note.clear();
        let found = job.and_then(|job| {
            let exe = self.qspice.clone().ok_or("QSPICE was not found.")?;
            Ok((job, simulator::viewer_exe(&exe)))
        });
        match found {
            Ok((job, netlister)) => {
                Task::perform(async move { job.resolve(&netlister) }, Message::Netlisted)
            }
            Err(e) => {
                self.sim_note = e;
                Task::none()
            }
        }
    }

    /// Run a netlist in QSPICE, starting the link on first use.
    fn run_netlist(&mut self, netlisted: Netlisted) {
        self.netlist_note = netlisted.note;
        let netlist = netlisted.netlist;
        let result = (|| {
            let exe = self.qspice.clone().ok_or("QSPICE was not found.")?;
            if self.sim.is_none() {
                self.sim = Some(simulator::open(&exe)?);
            }
            match self.sim.as_mut() {
                Some(sim) => sim.run(netlist),
                None => Ok::<_, String>(()),
            }
        })();
        if let Err(e) = result {
            self.sim_note = e;
        }
    }

    /// Rolls the page's drawing into a .qsch and asks where to save it. Cancelling saves
    /// nothing and says nothing.
    async fn roll_qsch(
        rolled: Result<(&'static str, Vec<u8>), String>,
    ) -> Result<Option<String>, String> {
        let (name, bytes) = rolled?;
        let stem = name.strip_suffix(".qsch").unwrap_or(name);
        let Some(handle) = rfd::AsyncFileDialog::new()
            .set_title("Save the rolled QSPICE schematic")
            .set_file_name(format!("{stem}.qsch"))
            .add_filter("QSPICE schematic (*.qsch)", &["qsch"])
            .save_file()
            .await
        else {
            return Ok(None);
        };
        let path = handle.path().to_path_buf();
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Some(path.display().to_string()))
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
            source: &self.netlist_note,
        }
    }
}

fn main() -> iced::Result {
    // A second copy exits without a window or a message. The lock lasts until `main` returns.
    let Ok(_instance) = single_instance::claim() else {
        return Ok(());
    };
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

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
            if page.is_calculate() && app.calculate_locked() {
                return Task::none();
            }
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
            Effect::Simulate(job) => return app.simulate(job),
            Effect::Roll(rolled) => return Task::perform(App::roll_qsch(rolled), Message::Rolled),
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
        Message::Set(set::Msg::Back) => update_back_to_menu(app),
        Message::Set(m) => return app.set.update(m).map(Message::Set),
        Message::ColorCalc(colorcode_page::Msg::Back) => update_back_to_menu(app),
        Message::ColorCalc(m) => app.color_calc.update(m),
        Message::Quiz(quiz_page::Msg::Back) => app.page = Page::Landing,
        Message::Quiz(m) => app.quiz.update(m, Instant::now()),
        Message::QuizTick(now) => app.quiz.tick(now),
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
        Message::Netlisted(netlisted) => app.run_netlist(netlisted),
        Message::Rolled(result) => match result {
            Ok(Some(path)) => app.sim_note = format!("wrote {path}"),
            Ok(None) => app.sim_note.clear(),
            Err(e) => app.sim_note = e,
        },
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
    let simulating = app.sim.as_ref().is_some_and(|s| s.needs_polling());
    let frames = if simulating || (plotting && app.refine_step < MAX_STEP) {
        iced::window::frames().map(Message::Tick)
    } else {
        Subscription::none()
    };
    // The quiz clock keeps running even while the Quiz page is not the one on screen.
    if app.quiz.needs_ticks() {
        Subscription::batch([
            frames,
            Subscription::run(quiz_ticker).map(Message::QuizTick),
        ])
    } else {
        frames
    }
}

/// Once a second, on its own thread, so the timer moves without redrawing everything.
fn quiz_ticker() -> impl iced::futures::Stream<Item = Instant> {
    iced::stream::channel(
        1,
        |mut out: iced::futures::channel::mpsc::Sender<Instant>| async move {
            use iced::futures::{channel::mpsc, SinkExt};
            let (tx, mut rx) = mpsc::unbounded::<Instant>();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(1));
                if tx.unbounded_send(Instant::now()).is_err() {
                    break;
                }
            });
            while let Some(now) = futures_next(&mut rx).await {
                if out.send(now).await.is_err() {
                    break;
                }
            }
        },
    )
}

async fn futures_next(
    rx: &mut iced::futures::channel::mpsc::UnboundedReceiver<Instant>,
) -> Option<Instant> {
    use iced::futures::StreamExt;
    rx.next().await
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
        Page::Sets => set::view(&app.set, theme).map(Message::Set),
        Page::Quiz => quiz_page::view(&app.quiz, theme).map(Message::Quiz),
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
mod quiz_lock_tests {
    use super::*;
    use pages::quiz_page::Msg;

    fn start_quiz(app: &mut App) {
        let _ = update(app, Message::Navigate(Page::Quiz));
        let _ = update(app, Message::Quiz(Msg::SetCount(2)));
        let _ = update(app, Message::Quiz(Msg::Start));
        assert!(app.quiz.is_running());
    }

    #[test]
    fn calculate_pages_cannot_be_opened_during_a_quiz() {
        let mut app = App::default();
        let _ = update(&mut app, Message::Navigate(Page::CalculateMenu));
        assert_eq!(app.page, Page::CalculateMenu, "open before the quiz");
        start_quiz(&mut app);
        for page in [
            Page::CalculateMenu,
            Page::Calculate(CalcId::Rc),
            Page::CalculateColor,
            Page::Sets,
        ] {
            let _ = update(&mut app, Message::Navigate(page));
            assert_eq!(app.page, Page::Quiz, "{page:?} should be locked");
        }
        // Other pages are not locked, and the quiz keeps running while away from it.
        let _ = update(&mut app, Message::Navigate(Page::PracticeMenu));
        assert_eq!(app.page, Page::PracticeMenu);
        assert!(app.quiz.is_running());
        let _ = update(&mut app, Message::Navigate(Page::Calculate(CalcId::Rl)));
        assert_eq!(app.page, Page::PracticeMenu);
    }

    #[test]
    fn calculate_opens_again_once_the_quiz_is_finished_or_abandoned() {
        let mut app = App::default();
        start_quiz(&mut app);
        let _ = update(&mut app, Message::Quiz(Msg::Finish));
        let _ = update(&mut app, Message::Quiz(Msg::Confirm));
        assert!(!app.quiz.is_running());
        let _ = update(&mut app, Message::Navigate(Page::CalculateMenu));
        assert_eq!(app.page, Page::CalculateMenu);

        let mut app = App::default();
        start_quiz(&mut app);
        let _ = update(&mut app, Message::Quiz(Msg::Abandon));
        let _ = update(&mut app, Message::Quiz(Msg::Confirm));
        let _ = update(&mut app, Message::Navigate(Page::Calculate(CalcId::Lcr)));
        assert_eq!(app.page, Page::Calculate(CalcId::Lcr));
    }

    #[test]
    fn a_hidden_timer_needs_no_ticks() {
        let mut app = App::default();
        let _ = update(&mut app, Message::Quiz(Msg::ShowTimer(false)));
        start_quiz(&mut app);
        assert!(!app.quiz.needs_ticks());
        let _ = update(&mut app, Message::Quiz(Msg::ShowTimer(true)));
        assert!(app.quiz.needs_ticks());
    }

    #[test]
    fn the_quiz_back_arrow_goes_home_and_the_clock_only_runs_during_a_quiz() {
        let mut app = App::default();
        assert!(!app.quiz.needs_ticks());
        start_quiz(&mut app);
        assert!(app.quiz.needs_ticks());
        let _ = update(&mut app, Message::Quiz(Msg::Back));
        assert_eq!(app.page, Page::Landing);
        assert!(app.quiz.is_running(), "leaving the page does not end it");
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
        let job = SimJob {
            builtin: app
                .calcs
                .netlist(CalcId::Rc, netlist::Analysis::Ac)
                .unwrap(),
            drawing: Err("unused".into()),
        };
        let _ = app.simulate(Ok(job));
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
            page: Page::Sets,
            ..App::default()
        };
        let _ = update(&mut app, Message::Set(set::Msg::Back));
        assert_eq!(app.page, Page::CalculateMenu);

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

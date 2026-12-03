//! Progress spinner output.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

use async_trait::async_trait;
use clap::ValueEnum;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};

use super::{
    DEFAULT_LABEL_WIDTH, Line, LineStyle, Message, ProgressOutput, Receiver, Sender, create_channel,
};
use crate::error::ColmenaResult;
use crate::job::JobId;

/// Characters the spinner is drawn with.
#[derive(Debug, Default, Clone, Copy, ValueEnum)]
pub enum SpinnerStyle {
    /// ASCII characters only
    Ascii,

    /// Braille patterns and check marks
    #[default]
    Unicode,

    /// Emoji clock faces
    Emoji,
}

static STYLE: OnceLock<SpinnerStyle> = OnceLock::new();

/// Sets the style of every spinner in this process.
pub fn set_style(style: SpinnerStyle) {
    STYLE.set(style).expect("The spinner style is set once");
}

/// Progress spinner output.
pub struct SpinnerOutput {
    /// Progress bars of the jobs.
    job_state: HashMap<JobId, JobState>,

    /// Progress bar for the meta job.
    meta_bar: ProgressBar,

    /// Last style printed to the meta bar.
    meta_style: LineStyle,

    /// Maximum label width for alignment.
    label_width: usize,

    multi: MultiProgress,
    sender: Option<Sender>,
    receiver: Receiver,
}

#[derive(Clone)]
struct JobState {
    /// Progress bar to draw to.
    bar: ProgressBar,

    /// Last style printed to the bar.
    ///
    /// This is used to regenerate the approproate style when the
    /// max label width changes.
    style: LineStyle,
}

impl SpinnerOutput {
    pub fn new() -> Self {
        let meta_bar = {
            ProgressBar::new(100)
                .with_style(get_spinner_style(DEFAULT_LABEL_WIDTH, LineStyle::Normal))
        };

        let (sender, receiver) = create_channel();

        Self {
            multi: MultiProgress::new(),
            job_state: HashMap::new(),
            meta_bar,
            meta_style: LineStyle::Normal,
            label_width: DEFAULT_LABEL_WIDTH,
            sender: Some(sender),
            receiver,
        }
    }

    /// Returns the state of a job.
    fn get_job_state(&mut self, job_id: JobId) -> JobState {
        if let Some(state) = self.job_state.get(&job_id) {
            state.clone()
        } else {
            let bar = ProgressBar::new(100).with_style(self.get_spinner_style(LineStyle::Normal));
            let bar = self.multi.add(bar);
            bar.enable_steady_tick(Duration::from_millis(100));

            let state = JobState {
                bar,
                style: LineStyle::Normal,
            };
            self.job_state.insert(job_id, state.clone());
            state
        }
    }

    fn print(&mut self, line: Line, meta: bool) {
        if line.label.len() > self.label_width {
            self.label_width = line.label.len();
            self.reset_styles();
        }

        let bar = if meta {
            if self.meta_style != line.style {
                self.meta_style = line.style;
                self.meta_bar.set_style(self.get_spinner_style(line.style));
            }

            self.meta_bar.clone()
        } else {
            let mut state = self.get_job_state(line.job_id);
            let bar = state.bar.clone();

            if state.style != line.style {
                state.style = line.style;
                bar.set_style(self.get_spinner_style(line.style));
                self.job_state.insert(line.job_id, state);
            }

            bar
        };

        bar.set_prefix(line.label);

        match line.style {
            LineStyle::Success | LineStyle::Failure => {
                bar.finish_with_message(line.text);
            }
            LineStyle::SuccessNoop => {
                bar.finish_and_clear();
            }
            _ => {
                bar.set_message(line.text);
            }
        }
    }

    /// Resets the styles of all known bars.
    fn reset_styles(&self) {
        for state in self.job_state.values() {
            let style = self.get_spinner_style(state.style);
            state.bar.set_style(style);
        }

        let style = self.get_spinner_style(self.meta_style);
        self.meta_bar.set_style(style);
    }

    fn get_spinner_style(&self, style: LineStyle) -> ProgressStyle {
        get_spinner_style(self.label_width, style)
    }
}

#[async_trait]
impl ProgressOutput for SpinnerOutput {
    async fn run_until_completion(mut self) -> ColmenaResult<Self> {
        let meta_bar = self.multi.add(self.meta_bar.clone());
        meta_bar.enable_steady_tick(Duration::from_millis(100));

        loop {
            let message = self.receiver.recv().await;

            if message.is_none() {
                return Ok(self);
            }

            let message = message.unwrap();

            match message {
                Message::Complete => {
                    // To work around https://github.com/console-rs/indicatif/issues/342
                    println!();

                    return Ok(self);
                }
                Message::Print(line) => {
                    self.print(line, false);
                }
                Message::PrintMeta(line) => {
                    self.print(line, true);
                }
                Message::HintLabelWidth(width) => {
                    if width > self.label_width {
                        self.label_width = width;
                        self.reset_styles();
                    }
                }
            }
        }
    }

    fn get_sender(&mut self) -> Option<Sender> {
        self.sender.take()
    }
}

fn get_spinner_style(label_width: usize, style: LineStyle) -> ProgressStyle {
    let (success, failure) = match STYLE.get().copied().unwrap_or_default() {
        SpinnerStyle::Ascii => (r"|/-\o", "xx"),
        SpinnerStyle::Unicode => ("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏✓", "✗✗"),
        SpinnerStyle::Emoji => ("🕛🕐🕑🕒🕓🕔🕕🕖🕗🕘🕙🕚✅", "❌❌"),
    };

    let (tick_chars, color) = match style {
        LineStyle::Normal => (success, ""),
        LineStyle::Success | LineStyle::SuccessNoop => (success, ":.bold.green"),
        LineStyle::Failure => (failure, ":.bold.red"),
    };

    let template =
        format!("{{prefix:>{label_width}.bold.dim}} {{spinner{color}}} {{elapsed}} {{wide_msg}}");

    ProgressStyle::default_spinner()
        .tick_chars(tick_chars)
        .template(&template)
        .unwrap()
}

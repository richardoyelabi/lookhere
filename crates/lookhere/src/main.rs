use std::io::IsTerminal;
use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use lookhere::bundle::{Thread, free_folder};
use lookhere::screen_text::PaddleText;
use lookhere::speech::{self, Said};
use lookhere::video::Video;
use lookhere::{models, take, video};

/// Turn screen recordings into a small bundle any AI agent can read.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Make one bundle from videos, from bundles made earlier, or both.
    Make(Make),
}

#[derive(clap::Args)]
struct Make {
    /// Video files, or folders holding earlier bundles
    #[arg(required = true)]
    inputs: Vec<PathBuf>,
    /// What to call it. Defaults to the first file's name
    #[arg(long)]
    title: Option<String>,
    /// Where to put the bundle. Defaults to a new folder here, named after the title
    #[arg(long)]
    out: Option<PathBuf>,
    /// Keep the order given instead of sorting by when each recording started
    #[arg(long)]
    keep_order: bool,
    /// Also write a zip to attach to a chat
    #[arg(long)]
    zip: bool,
    /// Use this WebVTT or SRT file instead of listening. Give one per video, in order
    #[arg(long, value_name = "FILE")]
    transcript: Vec<PathBuf>,
}

fn say(text: &str) {
    eprintln!("{text}");
}

fn listen(video: &Video) -> Result<Vec<Said>> {
    if !video.has_sound {
        return Ok(Vec::new());
    }
    let sound = video.sound()?;
    if speech::is_silent(&sound) {
        return Ok(Vec::new());
    }
    let model = models::get(&models::SPEECH, &models::folder()?, &say)?;
    say("Listening");
    speech::transcribe(&model[0], &sound)
}

fn make(options: Make) -> Result<()> {
    let videos = options.inputs.iter().filter(|input| !input.is_dir()).count();
    ensure!(
        options.transcript.is_empty() || options.transcript.len() == videos,
        "give one --transcript for each video, or none"
    );
    let first = options.inputs[0].file_stem().map(|stem| stem.to_string_lossy().into_owned());
    let title = options.title.or(first).unwrap_or("Recording".into());
    let here = std::env::current_dir()?;
    let folder = options.out.unwrap_or_else(|| free_folder(&here, &title));
    ensure!(!folder.exists(), "{} already exists", folder.display());

    let mut transcripts = options.transcript.iter();
    let mut reader = None;
    let mut takes = Vec::new();
    for input in &options.inputs {
        if input.is_dir() {
            takes.extend(Thread::open(input)?.takes);
            continue;
        }
        say(&format!("{}:", input.display()));
        let video = video::open(input)?;
        let narration = match transcripts.next() {
            Some(path) => std::fs::read_to_string(path)
                .map_err(anyhow::Error::from)
                .and_then(|text| speech::parse_transcript(&text))
                .with_context(|| format!("could not use {}", path.display()))?,
            None => listen(&video)?,
        };
        if reader.is_none() {
            let models = models::get(&models::TEXT, &models::folder()?, &say)?;
            reader = Some(PaddleText::load(&models[0], &models[1])?);
        }
        let reader = reader.as_ref().expect("loaded above");
        takes.push(take::make(&video, narration, reader, &say)?);
    }
    let thread = if options.keep_order {
        Thread::in_order(&title, takes)?
    } else {
        Thread::join(&title, takes)?
    };
    thread.save(&folder)?;
    let folder = folder.canonicalize()?;
    let (_, tokens) = thread.index();
    say(&format!(
        "\nAbout {} tokens to read, {} with every image opened.",
        tokens.index + tokens.look,
        tokens.everything
    ));
    if options.zip {
        let path = folder.with_file_name(format!(
            "{}.zip",
            folder.file_name().unwrap_or_default().to_string_lossy()
        ));
        std::fs::write(&path, thread.zip()?)?;
        say(&format!("To attach to a chat: {}", path.display()));
    }
    // The folder alone goes to standard output, so scripts can use it.
    if std::io::stdout().is_terminal() {
        println!("\nPaste this to an agent:\nRead {}/index.md. It is a screen recording I made for you.", folder.display());
    } else {
        println!("{}", folder.display());
    }
    Ok(())
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Make(options) => make(options),
    }
}

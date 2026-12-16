//! Windows backend: WinRT `SpeechSynthesizer` for the built-in voice and
//! `MediaPlayer` to play audio. One worker thread owns the player and the COM
//! apartment; calls send it a command and wait for "started". Audio stays in
//! memory. It never sends input to any app.

use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, SendError, Sender};
use std::time::Duration;

use windows::Media::Core::MediaSource;
use windows::Media::Playback::{MediaPlayer, MediaPlayerAudioCategory};
use windows::Media::SpeechSynthesis::{SpeechSynthesizer, VoiceInformation};
use windows::Storage::Streams::{DataWriter, IRandomAccessStream, InMemoryRandomAccessStream};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, Interface};

use super::{Audio, SystemVoice, VoiceError, VoicePlatform, pick_voice};

/// Synthesising a short answer takes well under a second; this only guards a hang.
const REPLY_TIMEOUT: Duration = Duration::from_secs(15);

enum Command {
    Play(Audio, Sender<Result<(), VoiceError>>),
    Say {
        text: String,
        language: String,
        voice: String,
        reply: Sender<Result<(), VoiceError>>,
    },
    Voices(Sender<Vec<SystemVoice>>),
    Stop,
}

#[derive(Default)]
pub struct Backend {
    worker: Mutex<Option<Sender<Command>>>,
}

impl Backend {
    pub fn new() -> Self {
        Self::default()
    }

    /// Send to the worker, starting it (again, if it died) as needed.
    fn send(&self, cmd: Command) -> Result<(), VoiceError> {
        let mut worker = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = cmd;
        for _ in 0..2 {
            let tx = match worker.as_ref() {
                Some(tx) => tx.clone(),
                None => {
                    let tx = spawn_worker()?;
                    *worker = Some(tx.clone());
                    tx
                }
            };
            match tx.send(cmd) {
                Ok(()) => return Ok(()),
                Err(SendError(back)) => {
                    *worker = None;
                    cmd = back;
                }
            }
        }
        Err(VoiceError::Os("the voice thread could not start".into()))
    }

    fn ask(
        &self,
        make: impl FnOnce(Sender<Result<(), VoiceError>>) -> Command,
    ) -> Result<(), VoiceError> {
        let (tx, rx) = mpsc::channel();
        self.send(make(tx))?;
        rx.recv_timeout(REPLY_TIMEOUT)
            .unwrap_or_else(|_| Err(VoiceError::Os("the voice did not start in time".into())))
    }
}

impl VoicePlatform for Backend {
    fn platform(&self) -> &'static str {
        "windows"
    }

    fn system_voices(&self) -> Vec<SystemVoice> {
        let (tx, rx) = mpsc::channel();
        if self.send(Command::Voices(tx)).is_err() {
            return Vec::new();
        }
        rx.recv_timeout(REPLY_TIMEOUT).unwrap_or_default()
    }

    fn play(&self, audio: Audio) -> Result<(), VoiceError> {
        self.ask(|reply| Command::Play(audio, reply))
    }

    fn say(&self, text: &str, language: &str, voice: &str) -> Result<(), VoiceError> {
        self.ask(|reply| Command::Say {
            text: text.to_string(),
            language: language.to_string(),
            voice: voice.to_string(),
            reply,
        })
    }

    fn stop(&self) {
        let worker = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tx) = worker.as_ref() {
            let _ = tx.send(Command::Stop);
        }
    }
}

fn spawn_worker() -> Result<Sender<Command>, VoiceError> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("isensei-voice".into())
        .spawn(move || run(rx))
        .map_err(|e| VoiceError::Os(format!("voice thread: {e}")))?;
    Ok(tx)
}

fn run(rx: Receiver<Command>) {
    // SAFETY: initialises COM (and WinRT) for this thread only; S_FALSE is fine.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut player: Option<MediaPlayer> = None;
    for cmd in rx {
        match cmd {
            Command::Stop => {
                if let Some(p) = &player {
                    let _ = p.Pause();
                }
            }
            Command::Play(audio, reply) => {
                let _ = reply.send(play_bytes(&mut player, &audio));
            }
            Command::Say {
                text,
                language,
                voice,
                reply,
            } => {
                let _ = reply.send(say(&mut player, &text, &language, &voice));
            }
            Command::Voices(reply) => {
                let _ = reply.send(
                    installed()
                        .map(|v| v.into_iter().map(|(s, _)| s).collect())
                        .unwrap_or_default(),
                );
            }
        }
    }
}

fn os(what: &str, e: windows::core::Error) -> VoiceError {
    VoiceError::Os(format!("{what}: {}", e.message()))
}

fn player(slot: &mut Option<MediaPlayer>) -> Result<&MediaPlayer, VoiceError> {
    if slot.is_none() {
        let p = MediaPlayer::new().map_err(|e| os("MediaPlayer", e))?;
        let _ = p.SetAudioCategory(MediaPlayerAudioCategory::Speech);
        *slot = Some(p);
    }
    slot.as_ref()
        .ok_or_else(|| VoiceError::Os("no player".into()))
}

fn play_stream(
    slot: &mut Option<MediaPlayer>,
    stream: &IRandomAccessStream,
    mime: &str,
) -> Result<(), VoiceError> {
    let source = MediaSource::CreateFromStream(stream, &HSTRING::from(mime))
        .map_err(|e| os("MediaSource", e))?;
    let p = player(slot)?;
    let _ = p.Pause();
    p.SetSource(&source).map_err(|e| os("SetSource", e))?;
    p.Play().map_err(|e| os("Play", e))
}

fn play_bytes(slot: &mut Option<MediaPlayer>, audio: &Audio) -> Result<(), VoiceError> {
    let stream = InMemoryRandomAccessStream::new().map_err(|e| os("stream", e))?;
    let writer = DataWriter::CreateDataWriter(&stream).map_err(|e| os("DataWriter", e))?;
    writer
        .WriteBytes(&audio.bytes)
        .map_err(|e| os("WriteBytes", e))?;
    writer
        .StoreAsync()
        .and_then(|op| op.join())
        .map_err(|e| os("StoreAsync", e))?;
    writer
        .FlushAsync()
        .and_then(|op| op.join())
        .map_err(|e| os("FlushAsync", e))?;
    writer.DetachStream().map_err(|e| os("DetachStream", e))?;
    stream.Seek(0).map_err(|e| os("Seek", e))?;
    let stream: IRandomAccessStream = stream.cast().map_err(|e| os("cast", e))?;
    play_stream(slot, &stream, audio.format.mime())
}

/// Installed voices with their WinRT handles.
fn installed() -> Result<Vec<(SystemVoice, VoiceInformation)>, VoiceError> {
    let all = SpeechSynthesizer::AllVoices().map_err(|e| os("AllVoices", e))?;
    let mut out = Vec::new();
    for info in all {
        let name = info
            .DisplayName()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let language = info.Language().map(|s| s.to_string()).unwrap_or_default();
        out.push((SystemVoice { name, language }, info));
    }
    Ok(out)
}

fn say(
    slot: &mut Option<MediaPlayer>,
    text: &str,
    language: &str,
    voice: &str,
) -> Result<(), VoiceError> {
    let voices = installed()?;
    let plain: Vec<SystemVoice> = voices.iter().map(|(v, _)| v.clone()).collect();
    let chosen = pick_voice(&plain, language, voice)
        .ok_or_else(|| VoiceError::NoVoice(language.to_string()))?;
    let info = voices
        .iter()
        .find(|(v, _)| v == chosen)
        .map(|(_, info)| info.clone())
        .ok_or_else(|| VoiceError::NoVoice(language.to_string()))?;
    let synth = SpeechSynthesizer::new().map_err(|e| os("SpeechSynthesizer", e))?;
    synth.SetVoice(&info).map_err(|e| os("SetVoice", e))?;
    let spoken = synth
        .SynthesizeTextToStreamAsync(&HSTRING::from(text))
        .and_then(|op| op.join())
        .map_err(|e| os("SynthesizeText", e))?;
    let mime = spoken
        .ContentType()
        .map(|s| s.to_string())
        .unwrap_or_else(|_| "audio/wav".into());
    let stream: IRandomAccessStream = spoken.cast().map_err(|e| os("cast", e))?;
    play_stream(slot, &stream, &mime)
}

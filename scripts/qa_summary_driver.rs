//! QA only: same production summary implementation, no bot/ASR/media or HTTP by default.
#![allow(dead_code)]
mod asr;
mod text_analysis;
use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::Value;
use std::io::{self, Read};

#[derive(Deserialize)]
struct Input { transcript: asr::Transcript, visual: Value }
fn main() -> Result<()> {
    let mut json = String::new();
    io::stdin().read_to_string(&mut json)?;
    let case: Input = serde_json::from_str(&json).context("invalid synthetic fixture")?;
    let original = text_analysis::original_transcript(&case.transcript);
    let text = if std::env::args().skip(1).any(|s| s == "--baseline-translate") && !case.transcript.segments.is_empty() {
        // Pre-change --summary followed the offline translation path first.
        text_analysis::prepare_transcript(&case.transcript)?
    } else { text_analysis::PreparedText {
        txt: original.clone(),
        is_russian: case.transcript.language == "ru",
        note: None,
    } };
    let result = text_analysis::summarize(&text, &case.visual)?;
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}

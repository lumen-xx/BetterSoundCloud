use std::time::{Duration, Instant};

use tokio::time::sleep;

use super::*;
use crate::decode::{Bytes, Input, Stream};
use crate::error::Error;
use crate::testing::wav;

const PART: usize = 200 * 1024;

fn engine() -> Engine {
    Engine::start(EngineConfig {
        silent: true,
        ..EngineConfig::default()
    })
}

fn song(seconds: f32) -> Bytes {
    wav(seconds, 440.0, 0.3)
}

fn options() -> LoadOptions {
    LoadOptions {
        expected_duration: Some(9.0),
        ..LoadOptions::default()
    }
}

async fn until(what: &str, check: impl Fn() -> bool) {
    let begun = Instant::now();
    while !check() {
        assert!(begun.elapsed() < Duration::from_secs(8), "{what}");
        sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn a_song_starts_before_it_is_complete_and_ends_at_its_end() {
    let engine = engine();
    let mut events = engine.subscribe();
    let song = song(3.0);
    let stream = Stream::default();
    let load = tokio::spawn({
        let (engine, stream) = (engine.clone(), stream.clone());
        async move { engine.load(Input::Stream(stream), options()).await }
    });
    sleep(Duration::from_millis(100)).await;
    assert!(!load.is_finished(), "there is nothing to play yet");
    stream.push(&song[..PART]);
    let loaded = load.await.unwrap().unwrap();
    assert_eq!(loaded.duration, Some(9.0));
    until("plays", || engine.position() > 0.05).await;
    stream.push(&song[PART..]);
    stream.finish();
    until("knows its length", || engine.duration().unwrap() < 4.0).await;
    let begun = Instant::now();
    loop {
        match events.try_recv() {
            Ok(Event::Ended { .. }) => break,
            Ok(Event::Error { message }) => panic!("{message}"),
            _ => sleep(Duration::from_millis(10)).await,
        }
        assert!(begun.elapsed() < Duration::from_secs(8), "never ended");
    }
    assert!(
        (engine.position() - 3.0).abs() < 0.2,
        "{}",
        engine.position()
    );
}

#[tokio::test]
async fn it_waits_for_a_slow_download_without_losing_its_place() {
    let engine = engine();
    let song = song(5.0);
    let stream = Stream::default();
    stream.push(&song[..PART]);
    engine
        .load(Input::Stream(stream.clone()), options())
        .await
        .unwrap();
    until("runs low", || engine.is_waiting()).await;
    let place = engine.position();
    assert!(place < 1.3, "{place}");
    sleep(Duration::from_millis(300)).await;
    assert!((engine.position() - place).abs() < 0.01);
    engine.pause();
    stream.push(&song[PART..]);
    stream.finish();
    until("has enough", || !engine.is_waiting()).await;
    sleep(Duration::from_millis(200)).await;
    assert!(!engine.is_playing(), "it was paused meanwhile");
    engine.play();
    until("goes on", || engine.position() > place + 0.2).await;
    assert!(engine.position() < place + 1.0);
}

#[tokio::test]
async fn a_jump_happens_as_soon_as_the_file_is_complete() {
    let engine = engine();
    let song = song(8.0);
    let stream = Stream::default();
    stream.push(&song[..PART]);
    engine
        .load(Input::Stream(stream.clone()), options())
        .await
        .unwrap();
    engine.seek(5.0).unwrap();
    assert_eq!(engine.position(), 5.0);
    assert!(engine.is_waiting());
    stream.push(&song[PART..]);
    stream.finish();
    until("jumps", || engine.is_playing() && engine.position() > 5.1).await;
    engine.seek(1.0).unwrap();
    until("jumps back", || (1.05..2.0).contains(&engine.position())).await;
}

#[tokio::test]
async fn jumping_works_after_a_song_was_streamed() {
    let engine = engine();
    let song = song(8.0);
    let stream = Stream::default();
    stream.push(&song[..PART]);
    engine
        .load(Input::Stream(stream.clone()), options())
        .await
        .unwrap();
    stream.push(&song[PART..]);
    stream.finish();
    sleep(Duration::from_millis(300)).await;
    engine.seek(6.0).unwrap();
    until("jumps", || engine.position() > 6.1).await;
    assert!(engine.is_playing());
}

#[tokio::test]
async fn a_download_that_breaks_off_is_an_error_or_an_early_end() {
    let engine = engine();
    let stream = Stream::default();
    stream.fail();
    let result = engine.load(Input::Stream(stream), options()).await;
    assert!(matches!(result, Err(Error::Interrupted)));

    let mut events = engine.subscribe();
    let stream = Stream::default();
    stream.push(&song(3.0)[..PART]);
    engine
        .load(Input::Stream(stream.clone()), options())
        .await
        .unwrap();
    until("runs low", || engine.is_waiting()).await;
    stream.fail();
    let begun = Instant::now();
    while !matches!(events.try_recv(), Ok(Event::Ended { .. })) {
        assert!(begun.elapsed() < Duration::from_secs(8), "never ended");
        sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn soundclouds_format_plays_before_it_is_complete() {
    const M4A: &[u8] = include_bytes!("../decode/fixtures/fragmented.m4a");
    let stream = Stream::default();
    stream.push(&M4A[..M4A.len() * 2 / 3]);
    let source = stream.open().unwrap();
    assert!(source.sample_rate().get() > 8000);
    stream.push(&M4A[M4A.len() * 2 / 3..]);
    stream.finish();
    let per_second = source.sample_rate().get() as f32 * source.channels().get() as f32;
    let seconds = source.count() as f32 / per_second;
    assert!((seconds - 3.0).abs() < 0.15, "{seconds}");
}

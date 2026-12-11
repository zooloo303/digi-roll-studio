use digi_core::{tonverk_kit::KitDraft, Content, History, Project, Session};
use digi_protocol::tonverk_instrument::{Instrument, InstrumentKind};
use std::sync::Arc;

#[test]
fn kit_sessions_preserve_mapping_labels_and_assets_and_gate_older_apps() {
    let mut draft = KitDraft {
        instrument: Instrument::parse(
            include_str!("../../../protocol/tests/fixtures/tonverk-synthetic-layered.eldrum"),
            InstrumentKind::Drum,
        )
        .unwrap(),
        ..KitDraft::default()
    };
    draft.labels[0] = "Kick".into();
    draft.add_asset("/samples/soft.wav".into());
    let session = Session {
        tonverk_kit: Some(Arc::new(draft)),
        ..Session::default()
    };
    let project = Project::new(session);
    assert_eq!(project.format, 2);
    let json = project.to_json().unwrap();
    assert_eq!(Project::from_json(&json).unwrap(), project);
    let legacy = Project::new(Session::default());
    assert_eq!(legacy.format, 1);
    assert!(Project::from_json(&legacy.to_json().unwrap())
        .unwrap()
        .session
        .tonverk_kit
        .is_none());
    assert!(Project::from_json(&json.replacen("\"format\":1", "\"format\":99", 1)).is_err());
}

#[test]
fn drafts_participate_in_undo_without_copying_audio_or_changing_desk_settings() {
    let mut session = Session::default();
    let mut history = History::default();
    history.begin(Content::of(&session));
    session.tonverk_kit = Some(Arc::new(KitDraft::default()));
    history.commit(&session);
    let first = session.tonverk_kit.clone().unwrap();
    history.begin(Content::of(&session));
    Arc::make_mut(session.tonverk_kit.as_mut().unwrap()).labels[7] = "Ride".into();
    history.commit(&session);
    session.tempo_bpm = 142.0;
    assert!(history.undo(&mut session));
    assert_eq!(
        session.tonverk_kit.as_ref().unwrap().labels[7],
        "Subtrack 8"
    );
    assert!(Arc::ptr_eq(session.tonverk_kit.as_ref().unwrap(), &first));
    assert_eq!(session.tempo_bpm, 142.0);
    assert!(history.undo(&mut session));
    assert!(session.tonverk_kit.is_none());
    assert!(history.redo(&mut session));
    assert!(history.redo(&mut session));
    assert_eq!(session.tonverk_kit.as_ref().unwrap().labels[7], "Ride");
}

#[test]
fn asset_names_do_not_alias_same_named_files_from_different_folders() {
    let mut draft = KitDraft::default();
    let first = draft.add_asset("/one/kick.wav".into());
    assert_eq!(draft.add_asset("/one/kick.wav".into()), first);
    let second = draft.add_asset("/two/kick.wav".into());
    assert_ne!(first, second);
    assert_eq!(draft.assets.len(), 2);
}

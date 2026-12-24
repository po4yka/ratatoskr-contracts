//! Schema self-validation and fixtures — tests F-1 to F-6 (`docs/TESTING.md` T1).
//!
//! `jsonschema` is a dev-dependency, so this is the only place the `json_schema` layer of
//! `fixtures/invalid-expectations.toml` can be exercised. The `serde` layer is exercised here and
//! by the library half of `cargo contracts check`.

#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a failed assertion in a test binary is the reporting mechanism, not a hazard"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ratatoskr_contractsc::fixtures::{Layer, expectation_key, load_expectations, walk_json};
use ratatoskr_contractsc::{GENERATOR_VERSION, Metadata, generate, registry};

/// One contract's fixtures, paired with everything needed to judge them.
struct Subject {
    /// Repository-relative fixture root, e.g. `fixtures/core/event-envelope`.
    fixtures_dir: String,
    /// The generated schema document.
    schema: serde_json::Value,
    /// Fully qualified Rust path of the canonical type.
    rust_path: String,
}

/// The repository root, derived from the compiled-in manifest directory.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("tools/contractsc sits two levels below the repository root")
        .to_path_buf()
}

/// The committed metadata.
fn committed() -> Metadata {
    let path = repo_root().join(Metadata::FILE_NAME);
    let text = std::fs::read_to_string(&path).expect("contracts.toml is committed");
    Metadata::parse(&text).expect("contracts.toml parses")
}

#[test]
fn social_source_analysis_completed_is_registered() {
    let declared = registry::event_payload_types();
    assert_eq!(
        declared.get("ratatoskr_social_contracts::SocialSourceAnalysisCompleted"),
        Some(&"knowledge.analysis.completed.v1"),
        "the cross-service completion payload must be registered with its canonical event type"
    );

    let metadata = committed();
    let contract = metadata
        .contracts
        .iter()
        .find(|contract| contract.id == "knowledge.social_source_analysis_completed")
        .expect("the completion payload must have contract metadata");
    assert_eq!(
        contract.fixtures_dir, "fixtures/events/knowledge.analysis.completed.v1",
        "the completion payload must have a dedicated fixture family"
    );
}

/// Every generated artifact, in memory. JSON-family only: the TypeScript family is not a JSON
/// Schema document and is validated by the determinism suite instead.
fn generated() -> BTreeMap<PathBuf, String> {
    generate(&committed(), GENERATOR_VERSION)
        .expect("the committed contracts generate")
        .into_iter()
        .filter(|(path, _)| path.to_string_lossy().ends_with(".schema.json"))
        .collect()
}

/// Every contract with fixtures, in metadata order.
///
/// A declared contract that produces no generated output is a failure, not a subject to drop: a
/// silently shrinking input set would let F-2 to F-6 pass over fewer and fewer families while
/// still reporting ok.
fn subjects() -> Vec<Subject> {
    let generated = generated();
    committed()
        .contracts
        .iter()
        .map(|contract| {
            let declared = contract.root_types.first().unwrap_or_else(|| {
                panic!("contract {} declares no root type", contract.id);
            });
            let body = generated
                .get(Path::new(&declared.output))
                .unwrap_or_else(|| panic!("{} produces no generated output", declared.rust_path));
            Subject {
                fixtures_dir: contract.fixtures_dir.clone(),
                schema: serde_json::from_str(body).expect("a generated schema is JSON"),
                rust_path: declared.rust_path.clone(),
            }
        })
        .collect()
}

/// Every acceptable fixture of one contract — `valid/` and `compat/` together.
///
/// Non-empty by assertion: a family whose fixtures were deleted must fail the test that covers
/// it, not quietly drop out of the loop.
fn acceptable_fixtures(fixtures_dir: &str) -> Vec<(String, String, serde_json::Value)> {
    let found: Vec<(String, String, serde_json::Value)> = ["valid/", "compat/"]
        .into_iter()
        .flat_map(|bucket| fixtures_in(fixtures_dir, bucket))
        .collect();
    assert!(
        !found.is_empty(),
        "{fixtures_dir} has no acceptable fixture, so this family is untested"
    );
    found
}

/// Every fixture under one contract whose repository-relative tail starts with `bucket`.
fn fixtures_in(fixtures_dir: &str, bucket: &str) -> Vec<(String, String, serde_json::Value)> {
    let root = repo_root().join(fixtures_dir);
    walk_json(&root)
        .into_iter()
        .filter_map(|absolute| {
            let tail = absolute
                .strip_prefix(&root)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            if !tail.starts_with(bucket) {
                return None;
            }
            let text = std::fs::read_to_string(&absolute).ok()?;
            let parsed = serde_json::from_str(&text)
                .unwrap_or_else(|error| panic!("{fixtures_dir}/{tail} is not JSON: {error}"));
            Some((tail, text, parsed))
        })
        .collect()
}

/// Deserializes into the canonical Rust type, then re-serializes to a `serde_json::Value`.
fn roundtrip(rust_path: &str, value: &serde_json::Value) -> Result<serde_json::Value, String> {
    let root = registry::root_types();
    let root = root
        .iter()
        .find(|candidate| candidate.rust_path == rust_path)
        .unwrap_or_else(|| panic!("{rust_path} is registered"));
    (root.roundtrip)(value)
}

/// Deserializes into the canonical Rust type, then renders it with the repository's canonical
/// JSON rule — which serializes the **typed value**, so struct fields keep declaration order.
#[expect(
    clippy::too_many_lines,
    reason = "the explicit exhaustive type-to-renderer dispatch is a test seam; splitting it would hide missing registered roots"
)]
fn canonical(rust_path: &str, value: &serde_json::Value) -> Result<String, String> {
    macro_rules! render {
        ($ty:ty) => {
            serde_json::from_value::<$ty>(value.clone())
                .map_err(|error| error.to_string())
                .and_then(|typed| {
                    ratatoskr_identifiers::canonical_json(&typed).map_err(|e| e.to_string())
                })
        };
    }
    match rust_path {
        "ratatoskr_ai_archive_contracts::AiArchiveImport" => {
            render!(ratatoskr_ai_archive_contracts::AiArchiveImport)
        }
        "ratatoskr_ai_archive_contracts::AiArchiveAnalysisCompleted" => {
            render!(ratatoskr_ai_archive_contracts::AiArchiveAnalysisCompleted)
        }
        "ratatoskr_ai_archive_contracts::AiArchiveSnapshot" => {
            render!(ratatoskr_ai_archive_contracts::AiArchiveSnapshot)
        }
        "ratatoskr_ai_archive_contracts::AiArchiveTombstone" => {
            render!(ratatoskr_ai_archive_contracts::AiArchiveTombstone)
        }
        "ratatoskr_ai_archive_contracts::AiArtifactAdded" => {
            render!(ratatoskr_ai_archive_contracts::AiArtifactAdded)
        }
        "ratatoskr_ai_archive_contracts::AiArtifactUpdated" => {
            render!(ratatoskr_ai_archive_contracts::AiArtifactUpdated)
        }
        "ratatoskr_ai_archive_contracts::AiConversation" => {
            render!(ratatoskr_ai_archive_contracts::AiConversation)
        }
        "ratatoskr_ai_archive_contracts::AiConversationAdded" => {
            render!(ratatoskr_ai_archive_contracts::AiConversationAdded)
        }
        "ratatoskr_ai_archive_contracts::AiConversationUpdated" => {
            render!(ratatoskr_ai_archive_contracts::AiConversationUpdated)
        }
        "ratatoskr_ai_archive_contracts::AiMessage" => {
            render!(ratatoskr_ai_archive_contracts::AiMessage)
        }
        "ratatoskr_ai_archive_contracts::AiProject" => {
            render!(ratatoskr_ai_archive_contracts::AiProject)
        }
        "ratatoskr_ai_archive_contracts::AiProjectAdded" => {
            render!(ratatoskr_ai_archive_contracts::AiProjectAdded)
        }
        "ratatoskr_ai_archive_contracts::AiProjectUpdated" => {
            render!(ratatoskr_ai_archive_contracts::AiProjectUpdated)
        }
        "ratatoskr_backup_contracts::DesiredBackupPolicy" => {
            render!(ratatoskr_backup_contracts::DesiredBackupPolicy)
        }
        "ratatoskr_backup_contracts::PolicyAcknowledged" => {
            render!(ratatoskr_backup_contracts::PolicyAcknowledged)
        }
        "ratatoskr_blob_transfer_contracts::UploadChunkReceipt" => {
            render!(ratatoskr_blob_transfer_contracts::UploadChunkReceipt)
        }
        "ratatoskr_blob_transfer_contracts::UploadCompletionOutcome" => {
            render!(ratatoskr_blob_transfer_contracts::UploadCompletionOutcome)
        }
        "ratatoskr_blob_transfer_contracts::UploadFinalizeRequest" => {
            render!(ratatoskr_blob_transfer_contracts::UploadFinalizeRequest)
        }
        "ratatoskr_blob_transfer_contracts::UploadSessionOpened" => {
            render!(ratatoskr_blob_transfer_contracts::UploadSessionOpened)
        }
        "ratatoskr_blob_transfer_contracts::UploadSessionRequest" => {
            render!(ratatoskr_blob_transfer_contracts::UploadSessionRequest)
        }
        "ratatoskr_blob_transfer_contracts::UploadStatusResponse" => {
            render!(ratatoskr_blob_transfer_contracts::UploadStatusResponse)
        }
        "ratatoskr_channel_digest_contracts::ChannelDigestRunRequested" => {
            render!(ratatoskr_channel_digest_contracts::ChannelDigestRunRequested)
        }
        "ratatoskr_channel_digest_contracts::ChannelDigestScheduleOccurrenceRequested" => {
            render!(ratatoskr_channel_digest_contracts::ChannelDigestScheduleOccurrenceRequested)
        }
        "ratatoskr_channel_digest_contracts::ChannelDigestSubscriptionSetRequested" => {
            render!(ratatoskr_channel_digest_contracts::ChannelDigestSubscriptionSetRequested)
        }
        "ratatoskr_channel_digest_contracts::KnowledgeChannelDigestRecapCompleted" => {
            render!(ratatoskr_channel_digest_contracts::KnowledgeChannelDigestRecapCompleted)
        }
        "ratatoskr_channel_digest_contracts::KnowledgeChannelDigestRecapFailed" => {
            render!(ratatoskr_channel_digest_contracts::KnowledgeChannelDigestRecapFailed)
        }
        "ratatoskr_channel_digest_contracts::KnowledgeChannelDigestRecapRequested" => {
            render!(ratatoskr_channel_digest_contracts::KnowledgeChannelDigestRecapRequested)
        }
        "ratatoskr_document_contracts::Document" => {
            render!(ratatoskr_document_contracts::Document)
        }
        "ratatoskr_error_contracts::ErrorEnvelope" => {
            render!(ratatoskr_error_contracts::ErrorEnvelope)
        }
        "ratatoskr_event_envelope::EventEnvelope" => {
            render!(ratatoskr_event_envelope::EventEnvelope)
        }
        "ratatoskr_event_envelope::CommandEnvelope" => {
            render!(ratatoskr_event_envelope::CommandEnvelope)
        }
        "ratatoskr_github_contracts::GitHubSyncRequested" => {
            render!(ratatoskr_github_contracts::GitHubSyncRequested)
        }
        "ratatoskr_github_contracts::RepositoryActionRequest" => {
            render!(ratatoskr_github_contracts::RepositoryActionRequest)
        }
        "ratatoskr_github_contracts::RepositoryActionResult" => {
            render!(ratatoskr_github_contracts::RepositoryActionResult)
        }
        "ratatoskr_github_contracts::RepositoryAnalysisCompleted" => {
            render!(ratatoskr_github_contracts::RepositoryAnalysisCompleted)
        }
        "ratatoskr_github_contracts::RepositoryAnalysisFailed" => {
            render!(ratatoskr_github_contracts::RepositoryAnalysisFailed)
        }
        "ratatoskr_github_contracts::RepositoryAnalysisRequested" => {
            render!(ratatoskr_github_contracts::RepositoryAnalysisRequested)
        }
        "ratatoskr_github_contracts::RepositoryPreviewRequest" => {
            render!(ratatoskr_github_contracts::RepositoryPreviewRequest)
        }
        "ratatoskr_github_contracts::RepositoryPreviewResponse" => {
            render!(ratatoskr_github_contracts::RepositoryPreviewResponse)
        }
        "ratatoskr_identifiers::BlobRef" => render!(ratatoskr_identifiers::BlobRef),
        "ratatoskr_notes_contracts::ConflictRaised" => {
            render!(ratatoskr_notes_contracts::ConflictRaised)
        }
        "ratatoskr_notes_contracts::ConflictResolved" => {
            render!(ratatoskr_notes_contracts::ConflictResolved)
        }
        "ratatoskr_notes_contracts::FileChanged" => {
            render!(ratatoskr_notes_contracts::FileChanged)
        }
        "ratatoskr_notes_contracts::FileWriteRequested" => {
            render!(ratatoskr_notes_contracts::FileWriteRequested)
        }
        "ratatoskr_notes_contracts::VaultConnected" => {
            render!(ratatoskr_notes_contracts::VaultConnected)
        }
        "ratatoskr_notes_contracts::VaultDisconnected" => {
            render!(ratatoskr_notes_contracts::VaultDisconnected)
        }
        "ratatoskr_notification_contracts::NotificationRaised" => {
            render!(ratatoskr_notification_contracts::NotificationRaised)
        }
        "ratatoskr_operation_contracts::AccountErasureAcknowledged" => {
            render!(ratatoskr_operation_contracts::AccountErasureAcknowledged)
        }
        "ratatoskr_operation_contracts::AccountErasureRequested" => {
            render!(ratatoskr_operation_contracts::AccountErasureRequested)
        }
        "ratatoskr_operation_contracts::OperationProgressed" => {
            render!(ratatoskr_operation_contracts::OperationProgressed)
        }
        "ratatoskr_operation_contracts::KnowledgeDeletionAcknowledged" => {
            render!(ratatoskr_operation_contracts::KnowledgeDeletionAcknowledged)
        }
        "ratatoskr_operation_contracts::PlatformStreamErasureRequested" => {
            render!(ratatoskr_operation_contracts::PlatformStreamErasureRequested)
        }
        "ratatoskr_operation_contracts::OperationReported" => {
            render!(ratatoskr_operation_contracts::OperationReported)
        }
        "ratatoskr_operation_contracts::OperationSnapshot" => {
            render!(ratatoskr_operation_contracts::OperationSnapshot)
        }
        "ratatoskr_operational_contracts::AuditEventPage" => {
            render!(ratatoskr_operational_contracts::AuditEventPage)
        }
        "ratatoskr_operational_contracts::OperationInspectionPage" => {
            render!(ratatoskr_operational_contracts::OperationInspectionPage)
        }
        "ratatoskr_operational_contracts::PublicStatusDocument" => {
            render!(ratatoskr_operational_contracts::PublicStatusDocument)
        }
        "ratatoskr_operational_contracts::ScheduleInspectionPage" => {
            render!(ratatoskr_operational_contracts::ScheduleInspectionPage)
        }
        "ratatoskr_sites_contracts::BundleManifest" => {
            render!(ratatoskr_sites_contracts::BundleManifest)
        }
        "ratatoskr_sites_contracts::DeployActivated" => {
            render!(ratatoskr_sites_contracts::DeployActivated)
        }
        "ratatoskr_sites_contracts::DeployRequest" => {
            render!(ratatoskr_sites_contracts::DeployRequest)
        }
        "ratatoskr_sites_contracts::DeployStored" => {
            render!(ratatoskr_sites_contracts::DeployStored)
        }
        "ratatoskr_sites_contracts::DraftChanged" => {
            render!(ratatoskr_sites_contracts::DraftChanged)
        }
        "ratatoskr_sites_contracts::Page" => render!(ratatoskr_sites_contracts::Page),
        "ratatoskr_sites_contracts::Release" => render!(ratatoskr_sites_contracts::Release),
        "ratatoskr_sites_contracts::ReleaseBuildRequested" => {
            render!(ratatoskr_sites_contracts::ReleaseBuildRequested)
        }
        "ratatoskr_sites_contracts::ReleasePublished" => {
            render!(ratatoskr_sites_contracts::ReleasePublished)
        }
        "ratatoskr_sites_contracts::SiteApprovalChanged" => {
            render!(ratatoskr_sites_contracts::SiteApprovalChanged)
        }
        "ratatoskr_sites_contracts::SiteEvent" => render!(ratatoskr_sites_contracts::SiteEvent),
        "ratatoskr_sites_contracts::SiteManifest" => {
            render!(ratatoskr_sites_contracts::SiteManifest)
        }
        "ratatoskr_social_contracts::SocialSourceCaptured" => {
            render!(ratatoskr_social_contracts::SocialSourceCaptured)
        }
        "ratatoskr_social_contracts::SocialCaptureRequested" => {
            render!(ratatoskr_social_contracts::SocialCaptureRequested)
        }
        "ratatoskr_social_contracts::SocialSourceAnalysisCompleted" => {
            render!(ratatoskr_social_contracts::SocialSourceAnalysisCompleted)
        }
        "ratatoskr_social_contracts::SocialSourceRemoved" => {
            render!(ratatoskr_social_contracts::SocialSourceRemoved)
        }
        "ratatoskr_social_contracts::SocialSourceSnapshot" => {
            render!(ratatoskr_social_contracts::SocialSourceSnapshot)
        }
        "ratatoskr_social_contracts::SocialSourceUpdated" => {
            render!(ratatoskr_social_contracts::SocialSourceUpdated)
        }
        "ratatoskr_channel_digest_contracts::ChannelDigestManifest" => {
            render!(ratatoskr_channel_digest_contracts::ChannelDigestManifest)
        }
        "ratatoskr_channel_digest_contracts::ChannelDigestResultPage" => {
            render!(ratatoskr_channel_digest_contracts::ChannelDigestResultPage)
        }
        "ratatoskr_channel_digest_contracts::ChannelDigestResultView" => {
            render!(ratatoskr_channel_digest_contracts::ChannelDigestResultView)
        }
        "ratatoskr_channel_digest_contracts::ChannelDigestSubscriptionPage" => {
            render!(ratatoskr_channel_digest_contracts::ChannelDigestSubscriptionPage)
        }
        "ratatoskr_operation_contracts::PlatformOperationCancelRequested" => {
            render!(ratatoskr_operation_contracts::PlatformOperationCancelRequested)
        }
        "ratatoskr_operation_contracts::PlatformScheduleRegistrationRequested" => {
            render!(ratatoskr_operation_contracts::PlatformScheduleRegistrationRequested)
        }
        "ratatoskr_document_contracts::ContentCaptureRequested" => {
            render!(ratatoskr_document_contracts::ContentCaptureRequested)
        }
        "ratatoskr_document_contracts::ContentDocumentExtracted" => {
            render!(ratatoskr_document_contracts::ContentDocumentExtracted)
        }
        "ratatoskr_backup_contracts::VaultBackupPolicyApplyRequested" => {
            render!(ratatoskr_backup_contracts::VaultBackupPolicyApplyRequested)
        }
        other => panic!("{other} is registered but has no canonical renderer in this test"),
    }
}

/// A format-checking validator for one generated schema.
///
/// `should_validate_formats(true)` is not the default in `jsonschema` 0.49: without it
/// `{"format": "uuid"}` accepts `"nope"`. Every identifier schema also carries an explicit
/// `pattern`, so a misconfigured validator elsewhere still cannot silently pass garbage.
fn validator(schema: &serde_json::Value) -> jsonschema::Validator {
    jsonschema::options()
        .should_validate_formats(true)
        .build(schema)
        .expect("a generated schema compiles as draft 2020-12")
}

/// F-1. Every generated file is a valid draft 2020-12 schema document.
#[test]
fn generated_schemas_are_valid_draft_2020_12() {
    for (path, body) in generated() {
        let document: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        jsonschema::meta::validate(&document)
            .unwrap_or_else(|error| panic!("{} is not a valid schema: {error}", path.display()));
    }
}

/// F-2. Every `valid/` and `compat/` fixture validates against its published schema, with format
/// checking switched on.
#[test]
fn valid_fixtures_pass_json_schema() {
    for subject in subjects() {
        let validator = validator(&subject.schema);
        for (tail, _, parsed) in acceptable_fixtures(&subject.fixtures_dir) {
            validator.validate(&parsed).unwrap_or_else(|error| {
                panic!(
                    "{}/{tail} fails its own schema: {error}",
                    subject.fixtures_dir
                )
            });
        }
    }
}

/// F-3. Every `valid/` and `compat/` fixture deserializes into its canonical Rust type.
#[test]
fn valid_fixtures_pass_serde() {
    for subject in subjects() {
        for (tail, _, parsed) in acceptable_fixtures(&subject.fixtures_dir) {
            roundtrip(&subject.rust_path, &parsed).unwrap_or_else(|error| {
                panic!(
                    "{}/{tail} is rejected by serde: {error}",
                    subject.fixtures_dir
                )
            });
        }
    }
}

/// F-4. Every `valid/` fixture is byte-canonical: two-space pretty, one trailing newline, LF, and
/// fields in struct-declaration order. Catches unsorted keys and non-canonical instants.
#[test]
fn valid_fixtures_are_byte_canonical() {
    for subject in subjects() {
        let found = fixtures_in(&subject.fixtures_dir, "valid/");
        assert!(
            !found.is_empty(),
            "{} has no valid/ fixture, so byte-canonicality is untested for it",
            subject.fixtures_dir
        );
        for (tail, text, parsed) in found {
            let rendered = canonical(&subject.rust_path, &parsed)
                .unwrap_or_else(|error| panic!("{}/{tail}: {error}", subject.fixtures_dir));
            assert_eq!(
                rendered, text,
                "{}/{tail} is not byte-canonical",
                subject.fixtures_dir
            );
        }
    }
}

/// F-5. Nothing a fixture carries is silently discarded on the way through the Rust type — the
/// tolerant-reader guarantee, asserted rather than assumed.
#[test]
fn valid_fixtures_roundtrip_losslessly() {
    for subject in subjects() {
        for (tail, _, parsed) in acceptable_fixtures(&subject.fixtures_dir) {
            let reemitted = roundtrip(&subject.rust_path, &parsed)
                .unwrap_or_else(|error| panic!("{}/{tail}: {error}", subject.fixtures_dir));
            let dropped = ratatoskr_identifiers::dropped_field_pointers(&parsed, &reemitted);
            assert!(
                dropped.is_empty(),
                "{}/{tail} loses {dropped:?}",
                subject.fixtures_dir
            );
        }
    }
}

/// F-6. Every `invalid/` fixture is rejected by **every** layer it declares, **accepted** by every
/// layer it does not, and the rejecting error text contains the declared substring.
///
/// The both-directions assertion is the point: a fixture that is invalid by accident — a typo
/// rather than the contract rule it claims to exercise — fails here.
#[test]
fn invalid_fixtures_are_rejected_for_the_declared_reason() {
    let expectations = load_expectations(&repo_root());
    let mut checked = 0usize;

    for subject in subjects() {
        let validator = validator(&subject.schema);
        for (tail, _, parsed) in fixtures_in(&subject.fixtures_dir, "invalid/") {
            let key = expectation_key(&subject.fixtures_dir, &tail);
            let expectation = expectations.get(&key).unwrap_or_else(|| {
                panic!("{key} has no entry in fixtures/invalid-expectations.toml")
            });

            let schema_error = validator
                .validate(&parsed)
                .err()
                .map(|error| error.to_string());
            let serde_error = roundtrip(&subject.rust_path, &parsed).err();

            let declares_schema = expectation.rejected_by.contains(&Layer::JsonSchema);
            assert_eq!(
                schema_error.is_some(),
                declares_schema,
                "{key}: rejected_by declares json_schema = {declares_schema} but the published \
                 schema said otherwise ({schema_error:?})"
            );
            let declares_serde = expectation.rejected_by.contains(&Layer::Serde);
            assert_eq!(
                serde_error.is_some(),
                declares_serde,
                "{key}: rejected_by declares serde = {declares_serde} but the canonical Rust type \
                 said otherwise ({serde_error:?})"
            );
            assert!(
                !expectation.rejected_by.is_empty(),
                "{key} declares no rejecting layer, so it is not a test of anything"
            );

            // The declared substring is matched against the strongest layer that rejected it: the
            // canonical Rust type when it is listed, otherwise the published schema.
            let text = serde_error.or(schema_error).unwrap_or_default();
            assert!(
                text.contains(&expectation.error_contains),
                "{key} was rejected with {text:?}, which does not contain {:?}",
                expectation.error_contains
            );
            assert!(
                !expectation.reason.trim().is_empty(),
                "{key} declares no reason, so a reviewer cannot tell what it proves"
            );
            checked += 1;
        }
    }
    assert_eq!(
        checked,
        expectations.len(),
        "every registration has exactly one fixture"
    );
}

/// The three notes event types of OBS-023, whose fixtures must refuse every unknown field.
const NOTES_EVENT_TYPES: [&str; 3] = [
    "notes.vault.connected.v1",
    "notes.vault.disconnected.v1",
    "notes.file.changed.v1",
];

/// A schedule fixture shows a service what to register, so its template must be a payload that the
/// scheduled command accepts.
#[test]
fn schedule_fixtures_hold_a_payload_of_the_command_they_name() {
    let commands = registry::command_payload_types();
    let mut checked = 0;
    for (tail, _, registration) in
        acceptable_fixtures("fixtures/commands/platform.schedule.registration_requested.v1")
    {
        let member = |name: &str| {
            registration
                .get(name)
                .unwrap_or_else(|| panic!("{tail} has no {name}"))
        };
        let command_type = member("command_type").as_str().expect("a string");
        // Platform's scheduler builds this payload from the occurrence and ignores the template.
        if command_type == "channel_digest.schedule.occurrence_requested.v1" {
            continue;
        }
        let (rust_path, _) = commands
            .iter()
            .find(|(_, registered)| **registered == command_type)
            .unwrap_or_else(|| panic!("{tail}: {command_type} is not a registered command"));
        if let Err(error) = roundtrip(rust_path, member("payload")) {
            panic!("{tail}: the payload is not a {command_type}: {error}");
        }
        checked += 1;
    }
    assert!(checked > 0, "no schedule fixture was checked");
}

/// Every invalid notes fixture is refused by serde and, where declared, by the published schema;
/// and each of the three types has an `unknown-field` fixture that both layers refuse, because a
/// notes event must never carry a member outside its schema (workspace spec
/// `notes-vault-connections`, "Connection events name the connection and never its secrets").
#[test]
fn notes_vault_fixtures_refuse_unknown_fields() {
    let expectations = load_expectations(&repo_root());
    let subjects = subjects();
    for event_type in NOTES_EVENT_TYPES {
        let fixtures_dir = format!("fixtures/events/{event_type}");
        let subject = subjects
            .iter()
            .find(|subject| subject.fixtures_dir == fixtures_dir)
            .unwrap_or_else(|| panic!("{event_type} is not registered in contracts.toml"));
        let validator = validator(&subject.schema);
        let invalid = fixtures_in(&fixtures_dir, "invalid/");
        assert!(!invalid.is_empty(), "{fixtures_dir} has no invalid fixture");

        let mut unknown_field_seen = false;
        for (tail, _, parsed) in invalid {
            let key = expectation_key(&fixtures_dir, &tail);
            let expectation = expectations.get(&key).unwrap_or_else(|| {
                panic!("{key} has no entry in fixtures/invalid-expectations.toml")
            });
            assert!(
                roundtrip(&subject.rust_path, &parsed).is_err(),
                "{key} is accepted by serde"
            );
            let declares_schema = expectation.rejected_by.contains(&Layer::JsonSchema);
            if declares_schema {
                assert!(
                    validator.validate(&parsed).is_err(),
                    "{key} is accepted by the published schema"
                );
            }
            if tail == "invalid/unknown-field.json" {
                assert!(
                    declares_schema && expectation.rejected_by.contains(&Layer::Serde),
                    "{key} must be refused by both json_schema and serde"
                );
                unknown_field_seen = true;
            }
        }
        assert!(
            unknown_field_seen,
            "{fixtures_dir} has no invalid/unknown-field.json fixture"
        );
    }
}

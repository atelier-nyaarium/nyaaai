//! Generated from the case groups by scripts/contract.ts. Do not edit.

use std::path::Path;

use nyaaai_contract::json::Value;
use nyaaai_testkit::cases::{run, run_with};

use super::shapes;

/// Runs one case kind. `root` is the project root.
pub fn dispatch(kind: &str, input: &Value, root: &Path) -> Option<Result<Value, String>> {
    Some(match kind {
        "json.roundTrip" => run::<shapes::JsonRoundTripInput, shapes::JsonRoundTripResult>(
            input,
            super::json::round_trip,
        ),
        "json.canonical" => run::<shapes::JsonCanonicalInput, shapes::JsonCanonicalResult>(
            input,
            super::json::canonical,
        ),
        "js.string" => {
            run::<shapes::JsStringInput, shapes::JsStringResult>(input, super::js::string)
        }
        "order.sortedTexts" => {
            run::<shapes::OrderSortedTextsInput, shapes::OrderSortedTextsResult>(
                input,
                super::order::sorted_texts,
            )
        }
        "base64.decode" => run::<shapes::Base64DecodeInput, shapes::Base64DecodeResult>(
            input,
            super::base64::decode,
        ),
        "headers.of" => {
            run::<shapes::HeadersOfInput, shapes::HeadersOfResult>(input, super::headers::of)
        }
        "headers.response" => run::<shapes::HeadersResponseInput, shapes::HeadersResponseResult>(
            input,
            super::headers::response,
        ),
        "shape.compatibleVersions" => run::<
            shapes::ShapeCompatibleVersionsInput,
            shapes::ShapeCompatibleVersionsResult,
        >(input, super::shape::compatible_versions),
        "contract.roundTrip" => run::<
            shapes::ContractRoundTripInput,
            shapes::ContractRoundTripResult,
        >(input, super::contract::round_trip),
        "time.parseIso" => run::<shapes::TimeParseIsoInput, shapes::TimeParseIsoResult>(
            input,
            super::time::parse_iso,
        ),
        "time.iso" => run::<shapes::TimeIsoInput, shapes::TimeIsoResult>(input, super::time::iso),
        "time.httpDate" => run::<shapes::TimeHttpDateInput, shapes::TimeHttpDateResult>(
            input,
            super::time::http_date,
        ),
        "time.retryAfter" => run::<shapes::TimeRetryAfterInput, shapes::TimeRetryAfterResult>(
            input,
            super::time::retry_after,
        ),
        "time.resetStamp" => run::<shapes::TimeResetStampInput, shapes::TimeResetStampResult>(
            input,
            super::time::reset_stamp,
        ),
        "time.dayKey" => {
            run::<shapes::TimeDayKeyInput, shapes::TimeDayKeyResult>(input, super::time::day_key)
        }
        "number.text" => {
            run::<shapes::NumberTextInput, shapes::NumberTextResult>(input, super::number::text)
        }
        "number.round" => {
            run::<shapes::NumberRoundInput, shapes::NumberRoundResult>(input, super::number::round)
        }
        "number.fixed" => {
            run::<shapes::NumberFixedInput, shapes::NumberFixedResult>(input, super::number::fixed)
        }
        "number.ofText" => run::<shapes::NumberOfTextInput, shapes::NumberOfTextResult>(
            input,
            super::number::of_text,
        ),
        "number.integerOfText" => run::<
            shapes::NumberIntegerOfTextInput,
            shapes::NumberIntegerOfTextResult,
        >(input, super::number::integer_of_text),
        "text.cuts" => {
            run::<shapes::TextCutsInput, shapes::TextCutsResult>(input, super::text::cuts)
        }
        "text.slices" => {
            run::<shapes::TextSlicesInput, shapes::TextSlicesResult>(input, super::text::slices)
        }
        "text.spaces" => {
            run::<shapes::TextSpacesInput, shapes::TextSpacesResult>(input, super::text::spaces)
        }
        "text.find" => {
            run::<shapes::TextFindInput, shapes::TextFindResult>(input, super::text::find)
        }
        "text.utf8Chunks" => run::<shapes::TextUtf8ChunksInput, shapes::TextUtf8ChunksResult>(
            input,
            super::text::utf8_chunks,
        ),
        "text.hasControl" => run::<shapes::TextHasControlInput, shapes::TextHasControlResult>(
            input,
            super::text::has_control,
        ),
        "text.pathSegment" => run::<shapes::TextPathSegmentInput, shapes::TextPathSegmentResult>(
            input,
            super::text::path_segment,
        ),
        "text.nfc" => run::<shapes::TextNfcInput, shapes::TextNfcResult>(input, super::text::nfc),
        "url.origin" => {
            run::<shapes::UrlOriginInput, shapes::UrlOriginResult>(input, super::url::origin)
        }
        "url.parts" => {
            run::<shapes::UrlPartsInput, shapes::UrlPartsResult>(input, super::url::parts)
        }
        "pattern.problems" => run::<shapes::PatternProblemsInput, shapes::PatternProblemsResult>(
            input,
            super::pattern::problems,
        ),
        "pattern.matches" => run::<shapes::PatternMatchesInput, shapes::PatternMatchesResult>(
            input,
            super::pattern::matches,
        ),
        "pattern.find" => {
            run::<shapes::PatternFindInput, shapes::PatternFindResult>(input, super::pattern::find)
        }
        "pattern.edits" => run::<shapes::PatternEditsInput, shapes::PatternEditsResult>(
            input,
            super::pattern::edits,
        ),
        "strictSchema.normalize" => run::<
            shapes::StrictSchemaNormalizeInput,
            shapes::StrictSchemaNormalizeResult,
        >(input, super::strict_schema::normalize),
        "strictSchema.problems" => run::<
            shapes::StrictSchemaProblemsInput,
            shapes::StrictSchemaProblemsResult,
        >(input, super::strict_schema::problems),
        "strictSchema.validate" => run::<
            shapes::StrictSchemaValidateInput,
            shapes::StrictSchemaValidateResult,
        >(input, super::strict_schema::validate),
        "strictSchema.validateList" => run::<
            shapes::StrictSchemaValidateListInput,
            shapes::StrictSchemaValidateListResult,
        >(input, super::strict_schema::validate_list),
        "sessionCut.rehomed" => run::<
            shapes::SessionCutRehomedInput,
            shapes::SessionCutRehomedResult,
        >(input, super::session_cut::rehomed),
        "sessionCut.refoldered" => run::<
            shapes::SessionCutRefolderedInput,
            shapes::SessionCutRefolderedResult,
        >(input, super::session_cut::refoldered),
        "sessionCut.index" => run::<shapes::SessionCutIndexInput, shapes::SessionCutIndexResult>(
            input,
            super::session_cut::index,
        ),
        "sessionCut.plan" => run::<shapes::SessionCutPlanInput, shapes::SessionCutPlanResult>(
            input,
            super::session_cut::plan,
        ),
        "sessionCut.planClone" => run::<
            shapes::SessionCutPlanCloneInput,
            shapes::SessionCutPlanCloneResult,
        >(input, super::session_cut::plan_clone),
        "sessionCut.summarizeAbove" => run::<
            shapes::SessionCutSummarizeAboveInput,
            shapes::SessionCutSummarizeAboveResult,
        >(input, super::session_cut::summarize_above),
        "sessionCut.cut" => run::<shapes::SessionCutCutInput, shapes::SessionCutCutResult>(
            input,
            super::session_cut::cut,
        ),
        "sessionCut.verify" => {
            run::<shapes::SessionCutVerifyInput, shapes::SessionCutVerifyResult>(
                input,
                super::session_cut::verify,
            )
        }
        "sessionCut.pickTurn" => run::<
            shapes::SessionCutPickTurnInput,
            shapes::SessionCutPickTurnResult,
        >(input, super::session_cut::pick_turn),
        "sessionCut.pickBySize" => run::<
            shapes::SessionCutPickBySizeInput,
            shapes::SessionCutPickBySizeResult,
        >(input, super::session_cut::pick_by_size),
        "sessionFile.linesOf" => run::<
            shapes::SessionFileLinesOfInput,
            shapes::SessionFileLinesOfResult,
        >(input, super::session_file::lines_of),
        "handoff.ofClaude" => run::<shapes::HandoffOfClaudeInput, shapes::HandoffOfClaudeResult>(
            input,
            super::handoff::of_claude,
        ),
        "handoff.ofOpenCode" => run::<
            shapes::HandoffOfOpenCodeInput,
            shapes::HandoffOfOpenCodeResult,
        >(input, super::handoff::of_open_code),
        "handoff.ofCopilot" => {
            run::<shapes::HandoffOfCopilotInput, shapes::HandoffOfCopilotResult>(
                input,
                super::handoff::of_copilot,
            )
        }
        "handoff.ofCodex" => run::<shapes::HandoffOfCodexInput, shapes::HandoffOfCodexResult>(
            input,
            super::handoff::of_codex,
        ),
        "handoff.codexSeed" => {
            run::<shapes::HandoffCodexSeedInput, shapes::HandoffCodexSeedResult>(
                input,
                super::handoff::codex_seed,
            )
        }
        "handoff.text" => {
            run::<shapes::HandoffTextInput, shapes::HandoffTextResult>(input, super::handoff::text)
        }
        "handoff.openCodeSeed" => run::<
            shapes::HandoffOpenCodeSeedInput,
            shapes::HandoffOpenCodeSeedResult,
        >(input, super::handoff::open_code_seed),
        "handoff.claudeSeed" => run::<
            shapes::HandoffClaudeSeedInput,
            shapes::HandoffClaudeSeedResult,
        >(input, super::handoff::claude_seed),
        "handoff.claudePlace" => run::<
            shapes::HandoffClaudePlaceInput,
            shapes::HandoffClaudePlaceResult,
        >(input, super::handoff::claude_place),
        "handoff.copilotSeed" => run::<
            shapes::HandoffCopilotSeedInput,
            shapes::HandoffCopilotSeedResult,
        >(input, super::handoff::copilot_seed),
        "handoff.thereAndBack" => run::<
            shapes::HandoffThereAndBackInput,
            shapes::HandoffThereAndBackResult,
        >(input, super::handoff::there_and_back),
        "thread.apply" => {
            run::<shapes::ThreadApplyInput, shapes::ThreadApplyResult>(input, super::thread::apply)
        }
        "thread.applyAll" => run::<shapes::ThreadApplyAllInput, shapes::ThreadApplyAllResult>(
            input,
            super::thread::apply_all,
        ),
        "thread.replay" => run::<shapes::ThreadReplayInput, shapes::ThreadReplayResult>(
            input,
            super::thread::replay,
        ),
        "thread.file" => run_with::<shapes::ThreadFileInput, shapes::ThreadFileResult>(
            input,
            root,
            super::thread::file,
        ),
        "thread.runsAbove" => run::<shapes::ThreadRunsAboveInput, shapes::ThreadRunsAboveResult>(
            input,
            super::thread::runs_above,
        ),
        "thread.shown" => {
            run::<shapes::ThreadShownInput, shapes::ThreadShownResult>(input, super::thread::shown)
        }
        "thread.branch" => run::<shapes::ThreadBranchInput, shapes::ThreadBranchResult>(
            input,
            super::thread::branch,
        ),
        "thread.effects" => run::<shapes::ThreadEffectsInput, shapes::ThreadEffectsResult>(
            input,
            super::thread::effects,
        ),
        "thread.handoff" => run::<shapes::ThreadHandoffInput, shapes::ThreadHandoffResult>(
            input,
            super::thread::handoff,
        ),
        "thread.fold" => {
            run::<shapes::ThreadFoldInput, shapes::ThreadFoldResult>(input, super::thread::fold)
        }
        "sessions.list" => run_with::<shapes::SessionsListInput, shapes::SessionsListResult>(
            input,
            root,
            super::sessions::list,
        ),
        "sessions.read" => run_with::<shapes::SessionsReadInput, shapes::SessionsReadResult>(
            input,
            root,
            super::sessions::read,
        ),
        "sessions.messages" => run_with::<
            shapes::SessionsMessagesInput,
            shapes::SessionsMessagesResult,
        >(input, root, super::sessions::messages),
        "sessions.move" => run_with::<shapes::SessionsMoveInput, shapes::SessionsMoveResult>(
            input,
            root,
            super::sessions::move_,
        ),
        "sessions.storeLoad" => run::<
            shapes::SessionsStoreLoadInput,
            shapes::SessionsStoreLoadResult,
        >(input, super::sessions::store_load),
        "sessions.openCodeCompact" => run::<
            shapes::SessionsOpenCodeCompactInput,
            shapes::SessionsOpenCodeCompactResult,
        >(input, super::sessions::open_code_compact),
        "sessions.openCodeSummary" => run::<
            shapes::SessionsOpenCodeSummaryInput,
            shapes::SessionsOpenCodeSummaryResult,
        >(input, super::sessions::open_code_summary),
        "sessions.copilotCompact" => run::<
            shapes::SessionsCopilotCompactInput,
            shapes::SessionsCopilotCompactResult,
        >(input, super::sessions::copilot_compact),
        "sessions.compactShare" => run::<
            shapes::SessionsCompactShareInput,
            shapes::SessionsCompactShareResult,
        >(input, super::sessions::compact_share),
        "sessions.rpcRead" => run::<shapes::SessionsRpcReadInput, shapes::SessionsRpcReadResult>(
            input,
            super::sessions::rpc_read,
        ),
        "sessions.rpcWrite" => {
            run::<shapes::SessionsRpcWriteInput, shapes::SessionsRpcWriteResult>(
                input,
                super::sessions::rpc_write,
            )
        }
        "sessions.codexStore" => run::<
            shapes::SessionsCodexStoreInput,
            shapes::SessionsCodexStoreResult,
        >(input, super::sessions::codex_store),
        "sessions.rpcPeer" => run::<shapes::SessionsRpcPeerInput, shapes::SessionsRpcPeerResult>(
            input,
            super::sessions::rpc_peer,
        ),
        "sessions.loadOf" => run::<shapes::SessionsLoadOfInput, shapes::SessionsLoadOfResult>(
            input,
            super::sessions::load_of,
        ),
        "sessions.load" => run_with::<shapes::SessionsLoadInput, shapes::SessionsLoadResult>(
            input,
            root,
            super::sessions::load,
        ),
        "sessions.open" => run::<shapes::SessionsOpenInput, shapes::SessionsOpenResult>(
            input,
            super::sessions::open,
        ),
        "paths.isInside" => run_with::<shapes::PathsIsInsideInput, shapes::PathsIsInsideResult>(
            input,
            root,
            super::paths::is_inside,
        ),
        "paths.resolveIn" => run_with::<shapes::PathsResolveInInput, shapes::PathsResolveInResult>(
            input,
            root,
            super::paths::resolve_in,
        ),
        "paths.folder" => run_with::<shapes::PathsFolderInput, shapes::PathsFolderResult>(
            input,
            root,
            super::paths::folder,
        ),
        "files.sha256" => {
            run::<shapes::FilesSha256Input, shapes::FilesSha256Result>(input, super::files::sha256)
        }
        "files.decode" => {
            run::<shapes::FilesDecodeInput, shapes::FilesDecodeResult>(input, super::files::decode)
        }
        "files.image" => {
            run::<shapes::FilesImageInput, shapes::FilesImageResult>(input, super::files::image)
        }
        "files.glob" => {
            run::<shapes::FilesGlobInput, shapes::FilesGlobResult>(input, super::files::glob)
        }
        "files.page" => {
            run::<shapes::FilesPageInput, shapes::FilesPageResult>(input, super::files::page)
        }
        "files.commit" => run_with::<shapes::FilesCommitInput, shapes::FilesCommitResult>(
            input,
            root,
            super::files::commit,
        ),
        "files.pack" => run_with::<shapes::FilesPackInput, shapes::FilesPackResult>(
            input,
            root,
            super::files::pack,
        ),
        "files.descriptors" => {
            run::<shapes::FilesDescriptorsInput, shapes::FilesDescriptorsResult>(
                input,
                super::files::descriptors,
            )
        }
        "files.refusals" => run::<shapes::FilesRefusalsInput, shapes::FilesRefusalsResult>(
            input,
            super::files::refusals,
        ),
        "shell.line" => {
            run::<shapes::ShellLineInput, shapes::ShellLineResult>(input, super::shell::line)
        }
        "shell.find" => run_with::<shapes::ShellFindInput, shapes::ShellFindResult>(
            input,
            root,
            super::shell::find,
        ),
        "shell.descriptors" => run_with::<
            shapes::ShellDescriptorsInput,
            shapes::ShellDescriptorsResult,
        >(input, root, super::shell::descriptors),
        "shell.refusals" => run::<shapes::ShellRefusalsInput, shapes::ShellRefusalsResult>(
            input,
            super::shell::refusals,
        ),
        "shell.lines" => {
            run::<shapes::ShellLinesInput, shapes::ShellLinesResult>(input, super::shell::lines)
        }
        "shell.pack" => run_with::<shapes::ShellPackInput, shapes::ShellPackResult>(
            input,
            root,
            super::shell::pack,
        ),
        "sources.parse" => run::<shapes::SourcesParseInput, shapes::SourcesParseResult>(
            input,
            super::sources::parse,
        ),
        "sources.frontMatter" => run::<
            shapes::SourcesFrontMatterInput,
            shapes::SourcesFrontMatterResult,
        >(input, super::sources::front_matter),
        "sources.marketplace" => run::<
            shapes::SourcesMarketplaceInput,
            shapes::SourcesMarketplaceResult,
        >(input, super::sources::marketplace),
        "sources.plugin" => run::<shapes::SourcesPluginInput, shapes::SourcesPluginResult>(
            input,
            super::sources::plugin,
        ),
        "sources.skill" => run::<shapes::SourcesSkillInput, shapes::SourcesSkillResult>(
            input,
            super::sources::skill,
        ),
        "sources.kind" => {
            run::<shapes::SourcesKindInput, shapes::SourcesKindResult>(input, super::sources::kind)
        }
        "sources.lock" => {
            run::<shapes::SourcesLockInput, shapes::SourcesLockResult>(input, super::sources::lock)
        }
        "sources.heldPath" => run::<shapes::SourcesHeldPathInput, shapes::SourcesHeldPathResult>(
            input,
            super::sources::held_path,
        ),
        "sources.treeHash" => run::<shapes::SourcesTreeHashInput, shapes::SourcesTreeHashResult>(
            input,
            super::sources::tree_hash,
        ),
        "sources.hold" => run_with::<shapes::SourcesHoldInput, shapes::SourcesHoldResult>(
            input,
            root,
            super::sources::hold,
        ),
        "sources.sweep" => run_with::<shapes::SourcesSweepInput, shapes::SourcesSweepResult>(
            input,
            root,
            super::sources::sweep,
        ),
        "sources.fetch" => run_with::<shapes::SourcesFetchInput, shapes::SourcesFetchResult>(
            input,
            root,
            super::sources::fetch,
        ),
        "sources.update" => run_with::<shapes::SourcesUpdateInput, shapes::SourcesUpdateResult>(
            input,
            root,
            super::sources::update,
        ),
        "sources.lockOf" => run::<shapes::SourcesLockOfInput, shapes::SourcesLockOfResult>(
            input,
            super::sources::lock_of,
        ),
        "sources.held" => run_with::<shapes::SourcesHeldInput, shapes::SourcesHeldResult>(
            input,
            root,
            super::sources::held,
        ),
        "sources.review" => run_with::<shapes::SourcesReviewInput, shapes::SourcesReviewResult>(
            input,
            root,
            super::sources::review,
        ),
        "sources.commands" => run::<shapes::SourcesCommandsInput, shapes::SourcesCommandsResult>(
            input,
            super::sources::commands,
        ),
        "sources.skillsListing" => run::<
            shapes::SourcesSkillsListingInput,
            shapes::SourcesSkillsListingResult,
        >(input, super::sources::skills_listing),
        "sources.heldSkills" => run_with::<
            shapes::SourcesHeldSkillsInput,
            shapes::SourcesHeldSkillsResult,
        >(input, root, super::sources::held_skills),
        "sources.heldText" => {
            run_with::<shapes::SourcesHeldTextInput, shapes::SourcesHeldTextResult>(
                input,
                root,
                super::sources::held_text,
            )
        }
        "sources.loadSkill" => {
            run::<shapes::SourcesLoadSkillInput, shapes::SourcesLoadSkillResult>(
                input,
                super::sources::load_skill,
            )
        }
        "sources.loadedSkills" => run::<
            shapes::SourcesLoadedSkillsInput,
            shapes::SourcesLoadedSkillsResult,
        >(input, super::sources::loaded_skills),
        "sources.agentMode" => {
            run::<shapes::SourcesAgentModeInput, shapes::SourcesAgentModeResult>(
                input,
                super::sources::agent_mode,
            )
        }
        "sources.skillSeen" => {
            run::<shapes::SourcesSkillSeenInput, shapes::SourcesSkillSeenResult>(
                input,
                super::sources::skill_seen,
            )
        }
        "env.shell" => {
            run::<shapes::EnvShellInput, shapes::EnvShellResult>(input, super::env::shell)
        }
        "env.cli" => run::<shapes::EnvCliInput, shapes::EnvCliResult>(input, super::env::cli),
        "windows.launchLine" => run::<
            shapes::WindowsLaunchLineInput,
            shapes::WindowsLaunchLineResult,
        >(input, super::windows::launch_line),
        "windows.shell" => run::<shapes::WindowsShellInput, shapes::WindowsShellResult>(
            input,
            super::windows::shell,
        ),
        "spool.run" => {
            run::<shapes::SpoolRunInput, shapes::SpoolRunResult>(input, super::spool::run)
        }
        "spawn.run" => run_with::<shapes::SpawnRunInput, shapes::SpawnRunResult>(
            input,
            root,
            super::spawn::run,
        ),
        "jobs.run" => {
            run_with::<shapes::JobsRunInput, shapes::JobsRunResult>(input, root, super::jobs::run)
        }
        "journal.run" => run_with::<shapes::JournalRunInput, shapes::JournalRunResult>(
            input,
            root,
            super::journal::run,
        ),
        "claude.versionIn" => run::<shapes::ClaudeVersionInInput, shapes::ClaudeVersionInResult>(
            input,
            super::claude::version_in,
        ),
        "testkit.entryKeys" => {
            run::<shapes::TestkitEntryKeysInput, shapes::TestkitEntryKeysResult>(
                input,
                super::testkit::entry_keys,
            )
        }
        "testkit.providerList" => run::<
            shapes::TestkitProviderListInput,
            shapes::TestkitProviderListResult,
        >(input, super::testkit::provider_list),
        "testkit.modelRegistry" => run::<
            shapes::TestkitModelRegistryInput,
            shapes::TestkitModelRegistryResult,
        >(input, super::testkit::model_registry),
        "testkit.deadline" => run::<shapes::TestkitDeadlineInput, shapes::TestkitDeadlineResult>(
            input,
            super::testkit::deadline,
        ),
        "testkit.usageSink" => {
            run::<shapes::TestkitUsageSinkInput, shapes::TestkitUsageSinkResult>(
                input,
                super::testkit::usage_sink,
            )
        }
        "testkit.timeOffset" => run::<
            shapes::TestkitTimeOffsetInput,
            shapes::TestkitTimeOffsetResult,
        >(input, super::testkit::time_offset),
        "testkit.timeOffsetRun" => run::<
            shapes::TestkitTimeOffsetRunInput,
            shapes::TestkitTimeOffsetRunResult,
        >(input, super::testkit::time_offset_run),
        "testkit.compactedSession" => run::<
            shapes::TestkitCompactedSessionInput,
            shapes::TestkitCompactedSessionResult,
        >(input, super::testkit::compacted_session),
        "testkit.wheel" => run::<shapes::TestkitWheelInput, shapes::TestkitWheelResult>(
            input,
            super::testkit::wheel,
        ),
        "testkit.scheduler" => {
            run::<shapes::TestkitSchedulerInput, shapes::TestkitSchedulerResult>(
                input,
                super::testkit::scheduler,
            )
        }
        "testkit.random" => run::<shapes::TestkitRandomInput, shapes::TestkitRandomResult>(
            input,
            super::testkit::random,
        ),
        "testkit.replay" => run_with::<shapes::TestkitReplayInput, shapes::TestkitReplayResult>(
            input,
            root,
            super::testkit::replay,
        ),
        "testkit.context" => run_with::<shapes::TestkitContextInput, shapes::TestkitContextResult>(
            input,
            root,
            super::testkit::context,
        ),
        "noticeText.texts" => run::<shapes::NoticeTextTextsInput, shapes::NoticeTextTextsResult>(
            input,
            super::notice_text::texts,
        ),
        "reminder.lines" => run::<shapes::ReminderLinesInput, shapes::ReminderLinesResult>(
            input,
            super::reminder::lines,
        ),
        "reminder.blocks" => run::<shapes::ReminderBlocksInput, shapes::ReminderBlocksResult>(
            input,
            super::reminder::blocks,
        ),
        "reminder.modes" => run::<shapes::ReminderModesInput, shapes::ReminderModesResult>(
            input,
            super::reminder::modes,
        ),
        "reminder.capped" => run::<shapes::ReminderCappedInput, shapes::ReminderCappedResult>(
            input,
            super::reminder::capped,
        ),
        "reminder.compose" => run::<shapes::ReminderComposeInput, shapes::ReminderComposeResult>(
            input,
            super::reminder::compose,
        ),
        "reminder.fingerprints" => run::<
            shapes::ReminderFingerprintsInput,
            shapes::ReminderFingerprintsResult,
        >(input, super::reminder::fingerprints),
        "reminder.cold" => run::<shapes::ReminderColdInput, shapes::ReminderColdResult>(
            input,
            super::reminder::cold,
        ),
        "reminder.lifetimes" => run::<
            shapes::ReminderLifetimesInput,
            shapes::ReminderLifetimesResult,
        >(input, super::reminder::lifetimes),
        "effort.ladder" => run::<shapes::EffortLadderInput, shapes::EffortLadderResult>(
            input,
            super::effort::ladder,
        ),
        "effort.resolve" => run::<shapes::EffortResolveInput, shapes::EffortResolveResult>(
            input,
            super::effort::resolve,
        ),
        "sse.items" => {
            run::<shapes::SseItemsInput, shapes::SseItemsResult>(input, super::sse::items)
        }
        "sse.splits" => {
            run::<shapes::SseSplitsInput, shapes::SseSplitsResult>(input, super::sse::splits)
        }
        "step.assemble" => run::<shapes::StepAssembleInput, shapes::StepAssembleResult>(
            input,
            super::step::assemble,
        ),
        "step.replies" => {
            run::<shapes::StepRepliesInput, shapes::StepRepliesResult>(input, super::step::replies)
        }
        "failure.message" => run::<shapes::FailureMessageInput, shapes::FailureMessageResult>(
            input,
            super::failure::message,
        ),
        "failure.of" => {
            run::<shapes::FailureOfInput, shapes::FailureOfResult>(input, super::failure::of)
        }
        "native.readers" => run::<shapes::NativeReadersInput, shapes::NativeReadersResult>(
            input,
            super::native::readers,
        ),
        "native.schemaPrompt" => run::<
            shapes::NativeSchemaPromptInput,
            shapes::NativeSchemaPromptResult,
        >(input, super::native::schema_prompt),
        "native.systemTexts" => run::<
            shapes::NativeSystemTextsInput,
            shapes::NativeSystemTextsResult,
        >(input, super::native::system_texts),
        "native.arguments" => run::<shapes::NativeArgumentsInput, shapes::NativeArgumentsResult>(
            input,
            super::native::arguments,
        ),
        "native.chunk" => {
            run::<shapes::NativeChunkInput, shapes::NativeChunkResult>(input, super::native::chunk)
        }
        "native.wireError" => run::<shapes::NativeWireErrorInput, shapes::NativeWireErrorResult>(
            input,
            super::native::wire_error,
        ),
        "native.streamFailure" => run::<
            shapes::NativeStreamFailureInput,
            shapes::NativeStreamFailureResult,
        >(input, super::native::stream_failure),
        "native.assembled" => run::<shapes::NativeAssembledInput, shapes::NativeAssembledResult>(
            input,
            super::native::assembled,
        ),
        "native.serving" => run::<shapes::NativeServingInput, shapes::NativeServingResult>(
            input,
            super::native::serving,
        ),
        "schemaProjection.project" => run::<
            shapes::SchemaProjectionProjectInput,
            shapes::SchemaProjectionProjectResult,
        >(input, super::schema_projection::project),
        "codec.encode" => {
            run::<shapes::CodecEncodeInput, shapes::CodecEncodeResult>(input, super::codec::encode)
        }
        "codec.appended" => run::<shapes::CodecAppendedInput, shapes::CodecAppendedResult>(
            input,
            super::codec::appended,
        ),
        "codec.stream" => {
            run::<shapes::CodecStreamInput, shapes::CodecStreamResult>(input, super::codec::stream)
        }
        "codec.complete" => run::<shapes::CodecCompleteInput, shapes::CodecCompleteResult>(
            input,
            super::codec::complete,
        ),
        "codec.failure" => run::<shapes::CodecFailureInput, shapes::CodecFailureResult>(
            input,
            super::codec::failure,
        ),
        "transport.exchange" => run_with::<
            shapes::TransportExchangeInput,
            shapes::TransportExchangeResult,
        >(input, root, super::transport::exchange),
        "transport.key" => run::<shapes::TransportKeyInput, shapes::TransportKeyResult>(
            input,
            super::transport::key,
        ),
        "budget.table" => {
            run::<shapes::BudgetTableInput, shapes::BudgetTableResult>(input, super::budget::table)
        }
        "budget.fetch" => {
            run::<shapes::BudgetFetchInput, shapes::BudgetFetchResult>(input, super::budget::fetch)
        }
        "budget.span" => {
            run::<shapes::BudgetSpanInput, shapes::BudgetSpanResult>(input, super::budget::span)
        }
        "secret.spellings" => run::<shapes::SecretSpellingsInput, shapes::SecretSpellingsResult>(
            input,
            super::secret::spellings,
        ),
        "secret.scrub" => {
            run::<shapes::SecretScrubInput, shapes::SecretScrubResult>(input, super::secret::scrub)
        }
        "entry.parse" => {
            run::<shapes::EntryParseInput, shapes::EntryParseResult>(input, super::entry::parse)
        }
        "entry.parseList" => run::<shapes::EntryParseListInput, shapes::EntryParseListResult>(
            input,
            super::entry::parse_list,
        ),
        "entry.sameOrigin" => run::<shapes::EntrySameOriginInput, shapes::EntrySameOriginResult>(
            input,
            super::entry::same_origin,
        ),
        "entry.id" => run::<shapes::EntryIdInput, shapes::EntryIdResult>(input, super::entry::id),
        "entry.secretKey" => run::<shapes::EntrySecretKeyInput, shapes::EntrySecretKeyResult>(
            input,
            super::entry::secret_key,
        ),
        "entry.binding" => run::<shapes::EntryBindingInput, shapes::EntryBindingResult>(
            input,
            super::entry::binding,
        ),
        "entry.keyFor" => {
            run::<shapes::EntryKeyForInput, shapes::EntryKeyForResult>(input, super::entry::key_for)
        }
        "entry.boundKey" => run::<shapes::EntryBoundKeyInput, shapes::EntryBoundKeyResult>(
            input,
            super::entry::bound_key,
        ),
        "entry.readBoundKey" => run::<
            shapes::EntryReadBoundKeyInput,
            shapes::EntryReadBoundKeyResult,
        >(input, super::entry::read_bound_key),
        "entry.travel" => {
            run::<shapes::EntryTravelInput, shapes::EntryTravelResult>(input, super::entry::travel)
        }
        "entry.row" => {
            run::<shapes::EntryRowInput, shapes::EntryRowResult>(input, super::entry::row)
        }
        "entry.addState" => run::<shapes::EntryAddStateInput, shapes::EntryAddStateResult>(
            input,
            super::entry::add_state,
        ),
        "entry.addDraft" => run::<shapes::EntryAddDraftInput, shapes::EntryAddDraftResult>(
            input,
            super::entry::add_draft,
        ),
        "entry.change" => {
            run::<shapes::EntryChangeInput, shapes::EntryChangeResult>(input, super::entry::change)
        }
        "entry.exportFile" => run::<shapes::EntryExportFileInput, shapes::EntryExportFileResult>(
            input,
            super::entry::export_file,
        ),
        "entry.importFile" => run::<shapes::EntryImportFileInput, shapes::EntryImportFileResult>(
            input,
            super::entry::import_file,
        ),
        "entry.edits" => {
            run::<shapes::EntryEditsInput, shapes::EntryEditsResult>(input, super::entry::edits)
        }
        "rowKey.build" => {
            run::<shapes::RowKeyBuildInput, shapes::RowKeyBuildResult>(input, super::row_key::build)
        }
        "rowKey.parse" => {
            run::<shapes::RowKeyParseInput, shapes::RowKeyParseResult>(input, super::row_key::parse)
        }
        "rowKey.shown" => {
            run::<shapes::RowKeyShownInput, shapes::RowKeyShownResult>(input, super::row_key::shown)
        }
        "rowKey.servedId" => run::<shapes::RowKeyServedIdInput, shapes::RowKeyServedIdResult>(
            input,
            super::row_key::served_id,
        ),
        "curated.rows" => {
            run::<shapes::CuratedRowsInput, shapes::CuratedRowsResult>(input, super::curated::rows)
        }
        "registry.testRecord" => run::<
            shapes::RegistryTestRecordInput,
            shapes::RegistryTestRecordResult,
        >(input, super::registry::test_record),
        "registry.parse" => run::<shapes::RegistryParseInput, shapes::RegistryParseResult>(
            input,
            super::registry::parse,
        ),
        "registry.scoped" => run::<shapes::RegistryScopedInput, shapes::RegistryScopedResult>(
            input,
            super::registry::scoped,
        ),
        "registry.rows" => run::<shapes::RegistryRowsInput, shapes::RegistryRowsResult>(
            input,
            super::registry::rows,
        ),
        "registry.offered" => run::<shapes::RegistryOfferedInput, shapes::RegistryOfferedResult>(
            input,
            super::registry::offered,
        ),
        "registry.list" => run::<shapes::RegistryListInput, shapes::RegistryListResult>(
            input,
            super::registry::list,
        ),
        "registry.select" => run::<shapes::RegistrySelectInput, shapes::RegistrySelectResult>(
            input,
            super::registry::select,
        ),
        "registry.passed" => run::<shapes::RegistryPassedInput, shapes::RegistryPassedResult>(
            input,
            super::registry::passed,
        ),
        "registry.ids" => {
            run::<shapes::RegistryIdsInput, shapes::RegistryIdsResult>(input, super::registry::ids)
        }
        "registry.modelPicks" => run::<
            shapes::RegistryModelPicksInput,
            shapes::RegistryModelPicksResult,
        >(input, super::registry::model_picks),
        "registry.modelTable" => run::<
            shapes::RegistryModelTableInput,
            shapes::RegistryModelTableResult,
        >(input, super::registry::model_table),
        "registry.settingsSnapshot" => run::<
            shapes::RegistrySettingsSnapshotInput,
            shapes::RegistrySettingsSnapshotResult,
        >(input, super::registry::settings_snapshot),
        "registry.modelEdits" => run::<
            shapes::RegistryModelEditsInput,
            shapes::RegistryModelEditsResult,
        >(input, super::registry::model_edits),
        "registry.testRefusals" => run::<
            shapes::RegistryTestRefusalsInput,
            shapes::RegistryTestRefusalsResult,
        >(input, super::registry::test_refusals),
        "registry.settingsText" => run::<
            shapes::RegistrySettingsTextInput,
            shapes::RegistrySettingsTextResult,
        >(input, super::registry::settings_text),
        "view.unknown" => {
            run::<shapes::ViewUnknownInput, shapes::ViewUnknownResult>(input, super::view::unknown)
        }
        "view.tiers" => {
            run::<shapes::ViewTiersInput, shapes::ViewTiersResult>(input, super::view::tiers)
        }
        "view.codecFacts" => run::<shapes::ViewCodecFactsInput, shapes::ViewCodecFactsResult>(
            input,
            super::view::codec_facts,
        ),
        "view.outputLimit" => run::<shapes::ViewOutputLimitInput, shapes::ViewOutputLimitResult>(
            input,
            super::view::output_limit,
        ),
        "view.runEffort" => run::<shapes::ViewRunEffortInput, shapes::ViewRunEffortResult>(
            input,
            super::view::run_effort,
        ),
        "retention.of" => {
            run::<shapes::RetentionOfInput, shapes::RetentionOfResult>(input, super::retention::of)
        }
        "retention.isZdr" => run::<shapes::RetentionIsZdrInput, shapes::RetentionIsZdrResult>(
            input,
            super::retention::is_zdr,
        ),
        "disposition.of" => run::<shapes::DispositionOfInput, shapes::DispositionOfResult>(
            input,
            super::disposition::of,
        ),
        "disposition.skipReason" => run::<
            shapes::DispositionSkipReasonInput,
            shapes::DispositionSkipReasonResult,
        >(input, super::disposition::skip_reason),
        "catalog.openrouterModels" => run::<
            shapes::CatalogOpenrouterModelsInput,
            shapes::CatalogOpenrouterModelsResult,
        >(input, super::catalog::openrouter_models),
        "catalog.openrouterEndpoints" => run::<
            shapes::CatalogOpenrouterEndpointsInput,
            shapes::CatalogOpenrouterEndpointsResult,
        >(input, super::catalog::openrouter_endpoints),
        "catalog.opencodeModels" => run::<
            shapes::CatalogOpencodeModelsInput,
            shapes::CatalogOpencodeModelsResult,
        >(input, super::catalog::opencode_models),
        "catalog.openrouterJoin" => run::<
            shapes::CatalogOpenrouterJoinInput,
            shapes::CatalogOpenrouterJoinResult,
        >(input, super::catalog::openrouter_join),
        "catalog.opencodeJoin" => run::<
            shapes::CatalogOpencodeJoinInput,
            shapes::CatalogOpencodeJoinResult,
        >(input, super::catalog::opencode_join),
        "catalog.perMillion" => run::<
            shapes::CatalogPerMillionInput,
            shapes::CatalogPerMillionResult,
        >(input, super::catalog::per_million),
        "catalog.expiry" => run::<shapes::CatalogExpiryInput, shapes::CatalogExpiryResult>(
            input,
            super::catalog::expiry,
        ),
        "catalog.standing" => run::<shapes::CatalogStandingInput, shapes::CatalogStandingResult>(
            input,
            super::catalog::standing,
        ),
        "catalog.openrouterRun" => run::<
            shapes::CatalogOpenrouterRunInput,
            shapes::CatalogOpenrouterRunResult,
        >(input, super::catalog::openrouter_run),
        "catalog.opencodeRun" => run::<
            shapes::CatalogOpencodeRunInput,
            shapes::CatalogOpencodeRunResult,
        >(input, super::catalog::opencode_run),
        "browse.openrouterModels" => run::<
            shapes::BrowseOpenrouterModelsInput,
            shapes::BrowseOpenrouterModelsResult,
        >(input, super::browse::openrouter_models),
        "browse.openrouterProviders" => run::<
            shapes::BrowseOpenrouterProvidersInput,
            shapes::BrowseOpenrouterProvidersResult,
        >(input, super::browse::openrouter_providers),
        "browse.openrouterBrowser" => run::<
            shapes::BrowseOpenrouterBrowserInput,
            shapes::BrowseOpenrouterBrowserResult,
        >(input, super::browse::openrouter_browser),
        "browse.openrouterHop" => run::<
            shapes::BrowseOpenrouterHopInput,
            shapes::BrowseOpenrouterHopResult,
        >(input, super::browse::openrouter_hop),
        "browse.openrouterPins" => run::<
            shapes::BrowseOpenrouterPinsInput,
            shapes::BrowseOpenrouterPinsResult,
        >(input, super::browse::openrouter_pins),
        "browse.opencodeBrowser" => run::<
            shapes::BrowseOpencodeBrowserInput,
            shapes::BrowseOpencodeBrowserResult,
        >(input, super::browse::opencode_browser),
        "browse.modelSearch" => run::<
            shapes::BrowseModelSearchInput,
            shapes::BrowseModelSearchResult,
        >(input, super::browse::model_search),
        "browse.modelCard" => run::<shapes::BrowseModelCardInput, shapes::BrowseModelCardResult>(
            input,
            super::browse::model_card,
        ),
        "browse.testCard" => run::<shapes::BrowseTestCardInput, shapes::BrowseTestCardResult>(
            input,
            super::browse::test_card,
        ),
        "browse.rowPrices" => run::<shapes::BrowseRowPricesInput, shapes::BrowseRowPricesResult>(
            input,
            super::browse::row_prices,
        ),
        "browse.modelDetails" => run::<
            shapes::BrowseModelDetailsInput,
            shapes::BrowseModelDetailsResult,
        >(input, super::browse::model_details),
        "kind.openrouterKey" => run::<
            shapes::KindOpenrouterKeyInput,
            shapes::KindOpenrouterKeyResult,
        >(input, super::kind::openrouter_key),
        "kind.lines" => {
            run::<shapes::KindLinesInput, shapes::KindLinesResult>(input, super::kind::lines)
        }
        "kind.providerView" => {
            run::<shapes::KindProviderViewInput, shapes::KindProviderViewResult>(
                input,
                super::kind::provider_view,
            )
        }
        "kind.facts" => {
            run::<shapes::KindFactsInput, shapes::KindFactsResult>(input, super::kind::facts)
        }
        "kind.check" => {
            run::<shapes::KindCheckInput, shapes::KindCheckResult>(input, super::kind::check)
        }
        "kind.limits" => {
            run::<shapes::KindLimitsInput, shapes::KindLimitsResult>(input, super::kind::limits)
        }
        "kind.codec" => {
            run::<shapes::KindCodecInput, shapes::KindCodecResult>(input, super::kind::codec)
        }
        "kind.disposition" => run::<shapes::KindDispositionInput, shapes::KindDispositionResult>(
            input,
            super::kind::disposition,
        ),
        "kind.route" => {
            run::<shapes::KindRouteInput, shapes::KindRouteResult>(input, super::kind::route)
        }
        "local.efforts" => run::<shapes::LocalEffortsInput, shapes::LocalEffortsResult>(
            input,
            super::local::efforts,
        ),
        "local.label" => {
            run::<shapes::LocalLabelInput, shapes::LocalLabelResult>(input, super::local::label)
        }
        "local.view" => {
            run::<shapes::LocalViewInput, shapes::LocalViewResult>(input, super::local::view)
        }
        "local.ollamaTags" => run::<shapes::LocalOllamaTagsInput, shapes::LocalOllamaTagsResult>(
            input,
            super::local::ollama_tags,
        ),
        "local.ollamaShow" => run::<shapes::LocalOllamaShowInput, shapes::LocalOllamaShowResult>(
            input,
            super::local::ollama_show,
        ),
        "local.ollamaNumCtx" => run::<
            shapes::LocalOllamaNumCtxInput,
            shapes::LocalOllamaNumCtxResult,
        >(input, super::local::ollama_num_ctx),
        "local.ollamaRunning" => run::<
            shapes::LocalOllamaRunningInput,
            shapes::LocalOllamaRunningResult,
        >(input, super::local::ollama_running),
        "local.lmstudioModels" => run::<
            shapes::LocalLmstudioModelsInput,
            shapes::LocalLmstudioModelsResult,
        >(input, super::local::lmstudio_models),
        "local.lmstudioLoaded" => run::<
            shapes::LocalLmstudioLoadedInput,
            shapes::LocalLmstudioLoadedResult,
        >(input, super::local::lmstudio_loaded),
        "local.llamacppModels" => run::<
            shapes::LocalLlamacppModelsInput,
            shapes::LocalLlamacppModelsResult,
        >(input, super::local::llamacpp_models),
        "local.llamacppProps" => run::<
            shapes::LocalLlamacppPropsInput,
            shapes::LocalLlamacppPropsResult,
        >(input, super::local::llamacpp_props),
        "local.llamacppModel" => run::<
            shapes::LocalLlamacppModelInput,
            shapes::LocalLlamacppModelResult,
        >(input, super::local::llamacpp_model),
        "local.compatibleModels" => run::<
            shapes::LocalCompatibleModelsInput,
            shapes::LocalCompatibleModelsResult,
        >(input, super::local::compatible_models),
        "local.compatibleTerms" => run::<
            shapes::LocalCompatibleTermsInput,
            shapes::LocalCompatibleTermsResult,
        >(input, super::local::compatible_terms),
        "local.reach" => {
            run::<shapes::LocalReachInput, shapes::LocalReachResult>(input, super::local::reach)
        }
        "local.server" => {
            run::<shapes::LocalServerInput, shapes::LocalServerResult>(input, super::local::server)
        }
        "local.catalogRun" => run::<shapes::LocalCatalogRunInput, shapes::LocalCatalogRunResult>(
            input,
            super::local::catalog_run,
        ),
        "local.flow" => {
            run::<shapes::LocalFlowInput, shapes::LocalFlowResult>(input, super::local::flow)
        }
        "local.kindFacts" => run::<shapes::LocalKindFactsInput, shapes::LocalKindFactsResult>(
            input,
            super::local::kind_facts,
        ),
        "local.kindCodec" => run::<shapes::LocalKindCodecInput, shapes::LocalKindCodecResult>(
            input,
            super::local::kind_codec,
        ),
        "local.kindDisposition" => run::<
            shapes::LocalKindDispositionInput,
            shapes::LocalKindDispositionResult,
        >(input, super::local::kind_disposition),
        "resolver.reach" => run::<shapes::ResolverReachInput, shapes::ResolverReachResult>(
            input,
            super::resolver::reach,
        ),
        "resolver.identity" => {
            run::<shapes::ResolverIdentityInput, shapes::ResolverIdentityResult>(
                input,
                super::resolver::identity,
            )
        }
        "resolver.keySource" => run::<
            shapes::ResolverKeySourceInput,
            shapes::ResolverKeySourceResult,
        >(input, super::resolver::key_source),
        "resolver.servedBy" => {
            run::<shapes::ResolverServedByInput, shapes::ResolverServedByResult>(
                input,
                super::resolver::served_by,
            )
        }
        "resolver.uses" => run::<shapes::ResolverUsesInput, shapes::ResolverUsesResult>(
            input,
            super::resolver::uses,
        ),
        "resolver.routes" => run::<shapes::ResolverRoutesInput, shapes::ResolverRoutesResult>(
            input,
            super::resolver::routes,
        ),
        "retry.wait" => {
            run::<shapes::RetryWaitInput, shapes::RetryWaitResult>(input, super::retry::wait)
        }
        "retry.lifetime" => run::<shapes::RetryLifetimeInput, shapes::RetryLifetimeResult>(
            input,
            super::retry::lifetime,
        ),
        "pool.step" => {
            run::<shapes::PoolStepInput, shapes::PoolStepResult>(input, super::pool::step)
        }
        "pool.verdict" => {
            run::<shapes::PoolVerdictInput, shapes::PoolVerdictResult>(input, super::pool::verdict)
        }
        "pool.instant" => {
            run::<shapes::PoolInstantInput, shapes::PoolInstantResult>(input, super::pool::instant)
        }
        "pool.probeAt" => {
            run::<shapes::PoolProbeAtInput, shapes::PoolProbeAtResult>(input, super::pool::probe_at)
        }
        "cost.step" => {
            run::<shapes::CostStepInput, shapes::CostStepResult>(input, super::cost::step)
        }
        "cost.price" => {
            run::<shapes::CostPriceInput, shapes::CostPriceResult>(input, super::cost::price)
        }
        "cost.reported" => run::<shapes::CostReportedInput, shapes::CostReportedResult>(
            input,
            super::cost::reported,
        ),
        "cost.longCache" => run::<shapes::CostLongCacheInput, shapes::CostLongCacheResult>(
            input,
            super::cost::long_cache,
        ),
        "usage.record" => {
            run::<shapes::UsageRecordInput, shapes::UsageRecordResult>(input, super::usage::record)
        }
        "usage.stats" => {
            run::<shapes::UsageStatsInput, shapes::UsageStatsResult>(input, super::usage::stats)
        }
        "usage.lines" => {
            run::<shapes::UsageLinesInput, shapes::UsageLinesResult>(input, super::usage::lines)
        }
        "usage.app" => {
            run::<shapes::UsageAppInput, shapes::UsageAppResult>(input, super::usage::app)
        }
        "usage.day" => {
            run::<shapes::UsageDayInput, shapes::UsageDayResult>(input, super::usage::day)
        }
        "usage.view" => {
            run::<shapes::UsageViewInput, shapes::UsageViewResult>(input, super::usage::view)
        }
        "usage.text" => {
            run::<shapes::UsageTextInput, shapes::UsageTextResult>(input, super::usage::text)
        }
        "gate.run" => run::<shapes::GateRunInput, shapes::GateRunResult>(input, super::gate::run),
        "keyReader.run" => run::<shapes::KeyReaderRunInput, shapes::KeyReaderRunResult>(
            input,
            super::key_reader::run,
        ),
        "health.run" => {
            run::<shapes::HealthRunInput, shapes::HealthRunResult>(input, super::health::run)
        }
        "health.registry" => run::<shapes::HealthRegistryInput, shapes::HealthRegistryResult>(
            input,
            super::health::registry,
        ),
        "health.vouched" => run::<shapes::HealthVouchedInput, shapes::HealthVouchedResult>(
            input,
            super::health::vouched,
        ),
        "health.keys" => {
            run::<shapes::HealthKeysInput, shapes::HealthKeysResult>(input, super::health::keys)
        }
        "lifecycle.run" => run::<shapes::LifecycleRunInput, shapes::LifecycleRunResult>(
            input,
            super::lifecycle::run,
        ),
        "meter.called" => {
            run::<shapes::MeterCalledInput, shapes::MeterCalledResult>(input, super::meter::called)
        }
        "stats.decode" => {
            run::<shapes::StatsDecodeInput, shapes::StatsDecodeResult>(input, super::stats::decode)
        }
        "stats.run" => {
            run::<shapes::StatsRunInput, shapes::StatsRunResult>(input, super::stats::run)
        }
        "engine.run" => {
            run::<shapes::EngineRunInput, shapes::EngineRunResult>(input, super::engine::run)
        }
        "conversation.run" => run::<shapes::ConversationRunInput, shapes::ConversationRunResult>(
            input,
            super::conversation::run,
        ),
        "conversation.ask" => run::<shapes::ConversationAskInput, shapes::ConversationAskResult>(
            input,
            super::conversation::ask,
        ),
        "toolHost.run" => {
            run::<shapes::ToolHostRunInput, shapes::ToolHostRunResult>(input, super::tool_host::run)
        }
        "rotation.window" => run::<shapes::RotationWindowInput, shapes::RotationWindowResult>(
            input,
            super::rotation::window,
        ),
        "rotation.plan" => run::<shapes::RotationPlanInput, shapes::RotationPlanResult>(
            input,
            super::rotation::plan,
        ),
        "rotation.summaryCap" => run::<
            shapes::RotationSummaryCapInput,
            shapes::RotationSummaryCapResult,
        >(input, super::rotation::summary_cap),
        "rotation.chunk" => run::<shapes::RotationChunkInput, shapes::RotationChunkResult>(
            input,
            super::rotation::chunk,
        ),
        "rotation.cut" => {
            run::<shapes::RotationCutInput, shapes::RotationCutResult>(input, super::rotation::cut)
        }
        "rotation.rooms" => run::<shapes::RotationRoomsInput, shapes::RotationRoomsResult>(
            input,
            super::rotation::rooms,
        ),
        "tester.notices" => run::<shapes::TesterNoticesInput, shapes::TesterNoticesResult>(
            input,
            super::tester::notices,
        ),
        "tester.run" => {
            run::<shapes::TesterRunInput, shapes::TesterRunResult>(input, super::tester::run)
        }
        _ => return None,
    })
}

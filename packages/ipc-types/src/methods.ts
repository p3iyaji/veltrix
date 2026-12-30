// Generated from schemas/ipc/v1 by scripts/generate.mjs. Do not edit; run `pnpm generate:ipc`.
import type {
  ApprovalConfirmInput,
  ApprovalConfirmResult,
  ApprovalListInput,
  ApprovalListResult,
  ApprovalRejectInput,
  ApprovalRejectResult,
  AuditExportInput,
  AuditExportResult,
  AuditListInput,
  AuditListResult,
  AuditVerifyInput,
  AuditVerifyResult,
  CatalogueGetInput,
  CatalogueGetResult,
  ChangeplanApplyInput,
  ChangeplanApplyResult,
  ChangeplanApproveInput,
  ChangeplanApproveResult,
  ChangeplanCreateInput,
  ChangeplanCreateResult,
  ChangeplanGetInput,
  ChangeplanGetResult,
  ChangeplanListInput,
  ChangeplanListResult,
  ChangeplanRejectInput,
  ChangeplanRejectResult,
  ChangeplanTemplatesInput,
  ChangeplanTemplatesResult,
  CompatCheckInput,
  CompatCheckResult,
  CompatReportGetInput,
  CompatReportGetResult,
  CompatReportListInput,
  CompatReportListResult,
  CompatTestInput,
  CompatTestResult,
  DependenciesGetInput,
  DependenciesGetResult,
  DependenciesSetInput,
  DependenciesSetResult,
  DeploymentApproveInput,
  DeploymentApproveResult,
  DeploymentCancelInput,
  DeploymentCancelResult,
  DeploymentGetInput,
  DeploymentGetResult,
  DeploymentListInput,
  DeploymentListResult,
  DeploymentLockTakeoverInput,
  DeploymentLockTakeoverResult,
  DeploymentRejectInput,
  DeploymentRejectResult,
  DeploymentStartInput,
  DeploymentStartResult,
  DiscoveryAnswersSaveInput,
  DiscoveryAnswersSaveResult,
  DiscoveryChangeDismissInput,
  DiscoveryChangeDismissResult,
  DiscoveryProfileGetInput,
  DiscoveryProfileGetResult,
  DiscoveryRunInput,
  DiscoveryRunResult,
  EngineDebugLoggingInput,
  EngineDebugLoggingResult,
  EngineHelloInput,
  EngineHelloResult,
  EngineShutdownInput,
  EngineShutdownResult,
  EngineStatusInput,
  EngineStatusResult,
  EnvironmentCompareInput,
  EnvironmentCompareResult,
  EnvironmentGetInput,
  EnvironmentGetResult,
  EnvironmentListInput,
  EnvironmentListResult,
  EnvironmentSaveInput,
  EnvironmentSaveResult,
  EnvironmentTargetBindInput,
  EnvironmentTargetBindResult,
  EnvironmentValidateInput,
  EnvironmentValidateResult,
  EventsSubscribeInput,
  EventsSubscribeResult,
  EventsUnsubscribeInput,
  EventsUnsubscribeResult,
  GenerateApplyInput,
  GenerateApplyResult,
  GeneratePreviewInput,
  GeneratePreviewResult,
  GitCommitInput,
  GitCommitResult,
  GitHooksInstallInput,
  GitHooksInstallResult,
  GitHooksRemoveInput,
  GitHooksRemoveResult,
  GitHooksStatusInput,
  GitHooksStatusResult,
  JobCancelInput,
  JobCancelResult,
  JobGetInput,
  JobGetResult,
  JobListInput,
  JobListResult,
  JobResumeInput,
  JobResumeResult,
  LogsExportInput,
  LogsExportResult,
  LogsReadInput,
  LogsReadResult,
  PipelineGateApproveInput,
  PipelineGateApproveResult,
  PipelineGateListInput,
  PipelineGateListResult,
  PipelineGateRejectInput,
  PipelineGateRejectResult,
  PipelineGetInput,
  PipelineGetResult,
  PipelinePlanInput,
  PipelinePlanResult,
  PipelineRunGetInput,
  PipelineRunGetResult,
  PipelineRunListInput,
  PipelineRunListResult,
  PipelineRunRerunInput,
  PipelineRunRerunResult,
  PipelineRunStartInput,
  PipelineRunStartResult,
  PipelineSaveInput,
  PipelineSaveResult,
  PipelineValidateInput,
  PipelineValidateResult,
  ProjectAddInput,
  ProjectAddResult,
  ProjectArchiveInput,
  ProjectArchiveResult,
  ProjectCachesClearInput,
  ProjectCachesClearResult,
  ProjectConfigApproveInput,
  ProjectConfigApproveResult,
  ProjectConfigReviewInput,
  ProjectConfigReviewResult,
  ProjectDeleteInput,
  ProjectDeleteResult,
  ProjectGetInput,
  ProjectGetResult,
  ProjectListInput,
  ProjectListResult,
  ProjectMoveInput,
  ProjectMoveResult,
  ProjectRenameInput,
  ProjectRenameResult,
  ProjectRestoreInput,
  ProjectRestoreResult,
  ProjectRootSetInput,
  ProjectRootSetResult,
  ReleaseGetInput,
  ReleaseGetResult,
  ReleaseListInput,
  ReleaseListResult,
  ReleaseSbomExportInput,
  ReleaseSbomExportResult,
  ReleaseTransferInput,
  ReleaseTransferResult,
  RepositoryInspectInput,
  RepositoryInspectResult,
  RepositoryTrustInput,
  RepositoryTrustResult,
  RuntimeCheckInput,
  RuntimeCheckResult,
  RuntimeDetectInput,
  RuntimeDetectResult,
  RuntimeGuideInput,
  RuntimeGuideResult,
  RuntimeSelectInput,
  RuntimeSelectResult,
  SecretDeleteInput,
  SecretDeleteResult,
  SecretListInput,
  SecretListResult,
  SecretSetInput,
  SecretSetResult,
  ServerAddInput,
  ServerAddResult,
  ServerCheckInput,
  ServerCheckResult,
  ServerHostkeyListInput,
  ServerHostkeyListResult,
  ServerHostkeyProbeInput,
  ServerHostkeyProbeResult,
  ServerHostkeyTrustInput,
  ServerHostkeyTrustResult,
  ServerInspectInput,
  ServerInspectResult,
  ServerInspectionGetInput,
  ServerInspectionGetResult,
  ServerKeyGenerateInput,
  ServerKeyGenerateResult,
  ServerKeyGetInput,
  ServerKeyGetResult,
  ServerKeyImportInput,
  ServerKeyImportResult,
  ServerKeyInstallInput,
  ServerKeyInstallResult,
  ServerListInput,
  ServerListResult,
  ServerRemoveInput,
  ServerRemoveResult,
  SettingsGetInput,
  SettingsGetResult,
  SettingsProjectSetInput,
  SettingsProjectSetResult,
  SettingsSecuritySetInput,
  SettingsSecuritySetResult,
  SettingsSetInput,
  SettingsSetResult,
  TriggerCheckInput,
  TriggerCheckResult,
  TriggerFireInput,
  TriggerFireResult,
  TriggerStatusInput,
  TriggerStatusResult,
  WorkspaceArchiveInput,
  WorkspaceArchiveResult,
  WorkspaceCreateInput,
  WorkspaceCreateResult,
  WorkspaceListInput,
  WorkspaceListResult,
  WorkspaceRenameInput,
  WorkspaceRenameResult,
  WorkspaceRestoreInput,
  WorkspaceRestoreResult,
} from "./generated";

/**
 * Every IPC method with a schema: the protocol minor that added it, its permission class,
 * whether it runs as a job, whether it needs an idempotency key, which clients may call it,
 * and whether its params use the {meta, input} envelope (all but engine.hello).
 */
export const METHODS = {
  "approval.confirm": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "approval.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "approval.reject": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "audit.export": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "audit.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "audit.verify": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "catalogue.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "changeplan.apply": {"since":"1.0","class":"remote-change","job":true,"idempotent":false,"clients":["desktop"],"envelope":true},
  "changeplan.approve": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "changeplan.create": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "changeplan.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "changeplan.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "changeplan.reject": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "changeplan.templates": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "compat.check": {"since":"1.0","class":"local-exec","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "compat.report.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "compat.report.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "compat.test": {"since":"1.0","class":"local-exec","job":true,"idempotent":false,"clients":["desktop"],"envelope":true},
  "dependencies.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "dependencies.set": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "deployment.approve": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "deployment.cancel": {"since":"1.0","class":"local-exec","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "deployment.get": {"since":"1.0","class":"read","job":false,"idempotent":true,"clients":["desktop"],"envelope":true},
  "deployment.list": {"since":"1.0","class":"read","job":false,"idempotent":true,"clients":["desktop"],"envelope":true},
  "deployment.lock.takeover": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "deployment.reject": {"since":"1.0","class":"local-exec","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "deployment.start": {"since":"1.0","class":"remote-change","job":true,"idempotent":false,"clients":["desktop"],"envelope":true},
  "discovery.answers.save": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "discovery.change.dismiss": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "discovery.profile.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "discovery.run": {"since":"1.0","class":"local-exec","job":true,"idempotent":false,"clients":["desktop"],"envelope":true},
  "engine.debug_logging": {"since":"1.0","class":"local-exec","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "engine.hello": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop","git-credential","trigger"],"envelope":false},
  "engine.shutdown": {"since":"1.0","class":"local-exec","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "engine.status": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "environment.compare": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "environment.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "environment.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "environment.save": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "environment.target.bind": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "environment.validate": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "events.subscribe": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "events.unsubscribe": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "generate.apply": {"since":"1.0","class":"repo-write","job":false,"idempotent":true,"clients":["desktop"],"envelope":true},
  "generate.preview": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "git.commit": {"since":"1.0","class":"repo-write","job":false,"idempotent":true,"clients":["desktop"],"envelope":true},
  "git.hooks.install": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "git.hooks.remove": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "git.hooks.status": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "job.cancel": {"since":"1.0","class":"local-exec","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "job.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "job.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "job.resume": {"since":"1.0","class":"local-exec","job":false,"idempotent":true,"clients":["desktop"],"envelope":true},
  "logs.export": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "logs.read": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "pipeline.gate.approve": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "pipeline.gate.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "pipeline.gate.reject": {"since":"1.0","class":"local-exec","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "pipeline.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "pipeline.plan": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "pipeline.run.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "pipeline.run.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "pipeline.run.rerun": {"since":"1.0","class":"local-exec","job":true,"idempotent":false,"clients":["desktop"],"envelope":true},
  "pipeline.run.start": {"since":"1.0","class":"local-exec","job":true,"idempotent":false,"clients":["desktop"],"envelope":true},
  "pipeline.save": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "pipeline.validate": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "project.add": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "project.archive": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "project.caches.clear": {"since":"1.0","class":"local-exec","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "project.config.approve": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "project.config.review": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "project.delete": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "project.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "project.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "project.move": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "project.rename": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "project.restore": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "project.root.set": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "release.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "release.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "release.sbom.export": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "release.transfer": {"since":"1.0","class":"remote-change","job":true,"idempotent":false,"clients":["desktop"],"envelope":true},
  "repository.inspect": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "repository.trust": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "runtime.check": {"since":"1.0","class":"local-exec","job":true,"idempotent":false,"clients":["desktop"],"envelope":true},
  "runtime.detect": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "runtime.guide": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "runtime.select": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "secret.delete": {"since":"1.0","class":"secret-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "secret.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "secret.set": {"since":"1.0","class":"secret-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.add": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.check": {"since":"1.0","class":"remote-read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.hostkey.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.hostkey.probe": {"since":"1.0","class":"local-exec","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.hostkey.trust": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.inspect": {"since":"1.0","class":"remote-read","job":true,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.inspection.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.key.generate": {"since":"1.0","class":"secret-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.key.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.key.import": {"since":"1.0","class":"secret-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.key.install": {"since":"1.0","class":"remote-change","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "server.remove": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "settings.get": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "settings.project.set": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "settings.security.set": {"since":"1.0","class":"high-risk","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "settings.set": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "trigger.check": {"since":"1.0","class":"local-exec","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "trigger.fire": {"since":"1.0","class":"local-exec","job":false,"idempotent":false,"clients":["trigger"],"envelope":true},
  "trigger.status": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "workspace.archive": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "workspace.create": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "workspace.list": {"since":"1.0","class":"read","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "workspace.rename": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
  "workspace.restore": {"since":"1.0","class":"repo-write","job":false,"idempotent":false,"clients":["desktop"],"envelope":true},
} as const;

export type Method = keyof typeof METHODS;

/** Input and result types per method. */
export interface MethodTypes {
  "approval.confirm": { input: ApprovalConfirmInput; result: ApprovalConfirmResult };
  "approval.list": { input: ApprovalListInput; result: ApprovalListResult };
  "approval.reject": { input: ApprovalRejectInput; result: ApprovalRejectResult };
  "audit.export": { input: AuditExportInput; result: AuditExportResult };
  "audit.list": { input: AuditListInput; result: AuditListResult };
  "audit.verify": { input: AuditVerifyInput; result: AuditVerifyResult };
  "catalogue.get": { input: CatalogueGetInput; result: CatalogueGetResult };
  "changeplan.apply": { input: ChangeplanApplyInput; result: ChangeplanApplyResult };
  "changeplan.approve": { input: ChangeplanApproveInput; result: ChangeplanApproveResult };
  "changeplan.create": { input: ChangeplanCreateInput; result: ChangeplanCreateResult };
  "changeplan.get": { input: ChangeplanGetInput; result: ChangeplanGetResult };
  "changeplan.list": { input: ChangeplanListInput; result: ChangeplanListResult };
  "changeplan.reject": { input: ChangeplanRejectInput; result: ChangeplanRejectResult };
  "changeplan.templates": { input: ChangeplanTemplatesInput; result: ChangeplanTemplatesResult };
  "compat.check": { input: CompatCheckInput; result: CompatCheckResult };
  "compat.report.get": { input: CompatReportGetInput; result: CompatReportGetResult };
  "compat.report.list": { input: CompatReportListInput; result: CompatReportListResult };
  "compat.test": { input: CompatTestInput; result: CompatTestResult };
  "dependencies.get": { input: DependenciesGetInput; result: DependenciesGetResult };
  "dependencies.set": { input: DependenciesSetInput; result: DependenciesSetResult };
  "deployment.approve": { input: DeploymentApproveInput; result: DeploymentApproveResult };
  "deployment.cancel": { input: DeploymentCancelInput; result: DeploymentCancelResult };
  "deployment.get": { input: DeploymentGetInput; result: DeploymentGetResult };
  "deployment.list": { input: DeploymentListInput; result: DeploymentListResult };
  "deployment.lock.takeover": { input: DeploymentLockTakeoverInput; result: DeploymentLockTakeoverResult };
  "deployment.reject": { input: DeploymentRejectInput; result: DeploymentRejectResult };
  "deployment.start": { input: DeploymentStartInput; result: DeploymentStartResult };
  "discovery.answers.save": { input: DiscoveryAnswersSaveInput; result: DiscoveryAnswersSaveResult };
  "discovery.change.dismiss": { input: DiscoveryChangeDismissInput; result: DiscoveryChangeDismissResult };
  "discovery.profile.get": { input: DiscoveryProfileGetInput; result: DiscoveryProfileGetResult };
  "discovery.run": { input: DiscoveryRunInput; result: DiscoveryRunResult };
  "engine.debug_logging": { input: EngineDebugLoggingInput; result: EngineDebugLoggingResult };
  "engine.hello": { input: EngineHelloInput; result: EngineHelloResult };
  "engine.shutdown": { input: EngineShutdownInput; result: EngineShutdownResult };
  "engine.status": { input: EngineStatusInput; result: EngineStatusResult };
  "environment.compare": { input: EnvironmentCompareInput; result: EnvironmentCompareResult };
  "environment.get": { input: EnvironmentGetInput; result: EnvironmentGetResult };
  "environment.list": { input: EnvironmentListInput; result: EnvironmentListResult };
  "environment.save": { input: EnvironmentSaveInput; result: EnvironmentSaveResult };
  "environment.target.bind": { input: EnvironmentTargetBindInput; result: EnvironmentTargetBindResult };
  "environment.validate": { input: EnvironmentValidateInput; result: EnvironmentValidateResult };
  "events.subscribe": { input: EventsSubscribeInput; result: EventsSubscribeResult };
  "events.unsubscribe": { input: EventsUnsubscribeInput; result: EventsUnsubscribeResult };
  "generate.apply": { input: GenerateApplyInput; result: GenerateApplyResult };
  "generate.preview": { input: GeneratePreviewInput; result: GeneratePreviewResult };
  "git.commit": { input: GitCommitInput; result: GitCommitResult };
  "git.hooks.install": { input: GitHooksInstallInput; result: GitHooksInstallResult };
  "git.hooks.remove": { input: GitHooksRemoveInput; result: GitHooksRemoveResult };
  "git.hooks.status": { input: GitHooksStatusInput; result: GitHooksStatusResult };
  "job.cancel": { input: JobCancelInput; result: JobCancelResult };
  "job.get": { input: JobGetInput; result: JobGetResult };
  "job.list": { input: JobListInput; result: JobListResult };
  "job.resume": { input: JobResumeInput; result: JobResumeResult };
  "logs.export": { input: LogsExportInput; result: LogsExportResult };
  "logs.read": { input: LogsReadInput; result: LogsReadResult };
  "pipeline.gate.approve": { input: PipelineGateApproveInput; result: PipelineGateApproveResult };
  "pipeline.gate.list": { input: PipelineGateListInput; result: PipelineGateListResult };
  "pipeline.gate.reject": { input: PipelineGateRejectInput; result: PipelineGateRejectResult };
  "pipeline.get": { input: PipelineGetInput; result: PipelineGetResult };
  "pipeline.plan": { input: PipelinePlanInput; result: PipelinePlanResult };
  "pipeline.run.get": { input: PipelineRunGetInput; result: PipelineRunGetResult };
  "pipeline.run.list": { input: PipelineRunListInput; result: PipelineRunListResult };
  "pipeline.run.rerun": { input: PipelineRunRerunInput; result: PipelineRunRerunResult };
  "pipeline.run.start": { input: PipelineRunStartInput; result: PipelineRunStartResult };
  "pipeline.save": { input: PipelineSaveInput; result: PipelineSaveResult };
  "pipeline.validate": { input: PipelineValidateInput; result: PipelineValidateResult };
  "project.add": { input: ProjectAddInput; result: ProjectAddResult };
  "project.archive": { input: ProjectArchiveInput; result: ProjectArchiveResult };
  "project.caches.clear": { input: ProjectCachesClearInput; result: ProjectCachesClearResult };
  "project.config.approve": { input: ProjectConfigApproveInput; result: ProjectConfigApproveResult };
  "project.config.review": { input: ProjectConfigReviewInput; result: ProjectConfigReviewResult };
  "project.delete": { input: ProjectDeleteInput; result: ProjectDeleteResult };
  "project.get": { input: ProjectGetInput; result: ProjectGetResult };
  "project.list": { input: ProjectListInput; result: ProjectListResult };
  "project.move": { input: ProjectMoveInput; result: ProjectMoveResult };
  "project.rename": { input: ProjectRenameInput; result: ProjectRenameResult };
  "project.restore": { input: ProjectRestoreInput; result: ProjectRestoreResult };
  "project.root.set": { input: ProjectRootSetInput; result: ProjectRootSetResult };
  "release.get": { input: ReleaseGetInput; result: ReleaseGetResult };
  "release.list": { input: ReleaseListInput; result: ReleaseListResult };
  "release.sbom.export": { input: ReleaseSbomExportInput; result: ReleaseSbomExportResult };
  "release.transfer": { input: ReleaseTransferInput; result: ReleaseTransferResult };
  "repository.inspect": { input: RepositoryInspectInput; result: RepositoryInspectResult };
  "repository.trust": { input: RepositoryTrustInput; result: RepositoryTrustResult };
  "runtime.check": { input: RuntimeCheckInput; result: RuntimeCheckResult };
  "runtime.detect": { input: RuntimeDetectInput; result: RuntimeDetectResult };
  "runtime.guide": { input: RuntimeGuideInput; result: RuntimeGuideResult };
  "runtime.select": { input: RuntimeSelectInput; result: RuntimeSelectResult };
  "secret.delete": { input: SecretDeleteInput; result: SecretDeleteResult };
  "secret.list": { input: SecretListInput; result: SecretListResult };
  "secret.set": { input: SecretSetInput; result: SecretSetResult };
  "server.add": { input: ServerAddInput; result: ServerAddResult };
  "server.check": { input: ServerCheckInput; result: ServerCheckResult };
  "server.hostkey.list": { input: ServerHostkeyListInput; result: ServerHostkeyListResult };
  "server.hostkey.probe": { input: ServerHostkeyProbeInput; result: ServerHostkeyProbeResult };
  "server.hostkey.trust": { input: ServerHostkeyTrustInput; result: ServerHostkeyTrustResult };
  "server.inspect": { input: ServerInspectInput; result: ServerInspectResult };
  "server.inspection.get": { input: ServerInspectionGetInput; result: ServerInspectionGetResult };
  "server.key.generate": { input: ServerKeyGenerateInput; result: ServerKeyGenerateResult };
  "server.key.get": { input: ServerKeyGetInput; result: ServerKeyGetResult };
  "server.key.import": { input: ServerKeyImportInput; result: ServerKeyImportResult };
  "server.key.install": { input: ServerKeyInstallInput; result: ServerKeyInstallResult };
  "server.list": { input: ServerListInput; result: ServerListResult };
  "server.remove": { input: ServerRemoveInput; result: ServerRemoveResult };
  "settings.get": { input: SettingsGetInput; result: SettingsGetResult };
  "settings.project.set": { input: SettingsProjectSetInput; result: SettingsProjectSetResult };
  "settings.security.set": { input: SettingsSecuritySetInput; result: SettingsSecuritySetResult };
  "settings.set": { input: SettingsSetInput; result: SettingsSetResult };
  "trigger.check": { input: TriggerCheckInput; result: TriggerCheckResult };
  "trigger.fire": { input: TriggerFireInput; result: TriggerFireResult };
  "trigger.status": { input: TriggerStatusInput; result: TriggerStatusResult };
  "workspace.archive": { input: WorkspaceArchiveInput; result: WorkspaceArchiveResult };
  "workspace.create": { input: WorkspaceCreateInput; result: WorkspaceCreateResult };
  "workspace.list": { input: WorkspaceListInput; result: WorkspaceListResult };
  "workspace.rename": { input: WorkspaceRenameInput; result: WorkspaceRenameResult };
  "workspace.restore": { input: WorkspaceRestoreInput; result: WorkspaceRestoreResult };
}

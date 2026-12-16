pub mod allowlist;
pub mod audit;
pub mod blackbox;
pub mod config;
pub mod error;
pub mod governor;
pub mod hygiene;
pub mod platform;
pub mod polkit;
pub mod processes;
pub mod storage;
pub mod telemetry;
pub mod tmog;

pub use allowlist::{
    DEFAULT_PROTECTED_COMMS, ProcessCandidate, ProtectedAllowlist, ProtectionError,
};
pub use audit::{
    AppliedFix, AuditFinding, AuditRemediation, AuditReport, AuditSeverity, build_unified_diff,
};

pub use blackbox::{
    BLACKBOX_MAX_BYTES, BlackBoxFrame, BlackBoxFrameRecord, BlackBoxRingBuffer, IncidentSnapshot,
    TopMemoryGroup, TopMemoryGroupRecord, write_incident_snapshot,
};

pub use config::{
    AgentsConfig, BuildsConfig, CargoConfig, Config, ContainersConfig, MeshConfig, ProfileName,
    SYSTEM_POLICY_PATH, TmpfsConfig, USER_CONFIG_REL_PATH,
};
pub use error::CoreError;
pub use governor::{GovernorAction, GovernorLevel, GovernorStateMachine, GovernorThresholds};
pub use hygiene::{
    AllowlistRoot, CacheCategory, DEV_ARTIFACT_DIR_NAMES, DeletionOutcome,
    FORBIDDEN_PATH_COMPONENTS, OpenFdHolder, SafetyGateError, contains_forbidden_component,
    lexical_normalize, validate_allowlisted_candidate,
};
pub use platform::{
    ContainerCapability, CpuIoCapability, FreezeCapability, HostHardware, MemoryCapCapability,
    PlatformBackend, PlatformCapabilities, PressureSignalCapability, TmpfsCapability,
    TrayCapability,
};
pub use polkit::{PolkitAction, build_pkexec_args};
pub use processes::{
    AggregatedProcessGroup, BUILTIN_MCP_LSP_SIGNATURES, DEFAULT_IDLE_AGENT_MEM_BYTES,
    DEFAULT_IDLE_DAEMON_MEM_BYTES, DEFAULT_MAX_MCP_DUPES, DEFAULT_MCP_MEM_THRESHOLD_BYTES,
    ProcessGroupBy, ProcessReport, ProcessSample, aggregate_processes, daemon_has_active_workload,
    detect_mcp_lsp_name, is_idle_high_mem_process, is_known_heavy_daemon, is_orphan_process,
    normalize_process_signature,
};
pub use telemetry::{
    HardeningStatus, MemoryTelemetry, MlockStatus, OomScoreStatus, PsiMetric, PsiStall,
    PsiTelemetry, SwapTelemetry, TelemetrySnapshot, TmpfsTelemetry, ZramTelemetry,
};
pub use tmog::{
    TMOG_INSTALL_URL, TmogAvailability, TmogLaunchOutcome, detect_tmog, detect_tmog_with_path_env,
    launch_tmog, launch_tmog_with_path_env,
};

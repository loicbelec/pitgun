//! Experimental mission bindings shared by participants and simulation hosts.
//! These are the existing Connect wire shapes. They carry no transport state.
use crate::{ArtifactIdentity, ExecutionId, Identifier, SimulationObservationV1};

/// An application registers these bindings locally. Matching the input alone
/// cannot authorize a role, and the output identity never selects downloaded code.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mission {
    pub role: Identifier,
    pub operation: Identifier,
    pub access: Access,
    pub input: ArtifactIdentity,
    pub output: ArtifactIdentity,
}

/// Advice is read-only. A proposal still needs host admission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Advice,
    Propose,
}

/// Assignment pinned by the host or loaded from a trusted local pairing.
/// This value alone is neither proof of authorization nor a provider identity.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub execution: ExecutionId,
    pub mission: Mission,
}

impl Grant {
    /// Check the execution and exact input schema, including its digest.
    /// The caller must also pin the mission and check output semantics.
    pub fn covers<T>(&self, observation: &SimulationObservationV1<T>) -> bool {
        self.execution == observation.metadata().execution_id
            && self.mission.input == observation.metadata().payload_schema
    }
}

/// The reason for a host fallback. The domain supplies the safe action.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FallbackReason {
    Timeout,
    InvalidResponse,
    ProviderUnavailable,
}

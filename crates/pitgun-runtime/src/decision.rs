//! A single host-owned decision boundary. This module has no solver,
//! participant, transport, storage, or wall clock. All times come from the host.
//!
//! An observation alone opens nothing. A host may open one window, admit one
//! legal proposal (or its own fallback) and release it once at a future tick.
//! Rebuild the same window from a committed prefix for deterministic replay.

use pitgun_contract::{
    Digest, SimulationObservationV1,
    mission::{Access, FallbackReason, Grant},
};
use serde::Serialize;
use std::fmt;

/// Match the original host record or the complete scoped assignment.
/// Always use the full observation digest, never the payload digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding<'a> {
    Host(Digest),
    Scoped {
        grant: &'a Grant,
        observation: Digest,
    },
}

/// Host receipt kept in memory until its effect boundary. Persist its contents
/// in the domain journal alongside the binding and the effective tick. A
/// fallback cannot smuggle a participant's action into the simulation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution<A> {
    Proposed { at: u64, action: A },
    Fallback { at: u64, reason: FallbackReason },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionError {
    InvalidWindow,
    NotAuthorized,
    InvalidObservation,
    WrongBinding,
    OutsideWindow,
    InvalidAction,
    AlreadyResolved,
    Unresolved,
    WrongEffectTick,
    AlreadyReleased,
}

impl fmt::Display for DecisionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidWindow => "empty response interval or non-future effect",
            Self::NotAuthorized => "assignment does not permit proposals on this observation",
            Self::InvalidObservation => "cannot identify this observation",
            Self::WrongBinding => "decision does not match the open observation and assignment",
            Self::OutsideWindow => "decision is outside the response interval",
            Self::InvalidAction => "action rejected by domain policy",
            Self::AlreadyResolved => "decision already recorded",
            Self::Unresolved => "no decision recorded",
            Self::WrongEffectTick => "wrong effect boundary",
            Self::AlreadyReleased => "decision already released",
        })
    }
}
impl std::error::Error for DecisionError {}

enum State<A> {
    Open,
    Pending(Resolution<A>),
    Released,
}

/// Single writer, single slot. The host owns authorization, effect application
/// and durable idempotency. Releasing a decision is not proof of its application.
/// Deliberately not Clone, and never deserialized from participant input.
pub struct DecisionWindow<'g, A> {
    binding: Binding<'g>,
    opens: u64,
    deadline: u64,
    effect_tick: u64,
    state: State<A>,
}

impl<'g, A> DecisionWindow<'g, A> {
    /// An already authorized host boundary on one logical simulation clock.
    /// The signed host policy owns the observation and permitted action menu.
    pub fn host(
        observation: Digest,
        opens: u64,
        deadline: u64,
        effect_tick: u64,
    ) -> Result<Self, DecisionError> {
        if opens >= deadline || deadline > effect_tick {
            return Err(DecisionError::InvalidWindow);
        }
        Ok(Self {
            binding: Binding::Host(observation),
            opens,
            deadline,
            effect_tick,
            state: State::Open,
        })
    }

    /// A trusted assignment and a released, domain-validated observation.
    /// The response budget is elapsed host time starting at zero. The effect
    /// belongs to the observation clock. Never compare these two clocks.
    pub fn scoped<T: Serialize>(
        grant: &'g Grant,
        observation: &SimulationObservationV1<T>,
        response_budget: u64,
        effect_tick: u64,
    ) -> Result<Self, DecisionError> {
        if grant.mission.access != Access::Propose || !grant.covers(observation) {
            return Err(DecisionError::NotAuthorized);
        }
        if response_budget == 0 || effect_tick <= observation.metadata().observed_through_tick {
            return Err(DecisionError::InvalidWindow);
        }
        let observation = observation
            .digest()
            .map_err(|_| DecisionError::InvalidObservation)?;
        Ok(Self {
            binding: Binding::Scoped { grant, observation },
            opens: 0,
            deadline: response_budget,
            effect_tick,
            state: State::Open,
        })
    }

    /// The host supplies the arrival time and validates the decoded action
    /// against the current domain constraints. Rejections leave the slot open.
    pub fn propose(
        &mut self,
        binding: Binding<'_>,
        at: u64,
        action: A,
        allowed: impl FnOnce(&A) -> bool,
    ) -> Result<(), DecisionError> {
        self.check(binding, at, false)?;
        if !allowed(&action) {
            return Err(DecisionError::InvalidAction);
        }
        self.state = State::Pending(Resolution::Proposed { at, action });
        Ok(())
    }

    /// Host only. A timeout is recorded exactly at the deadline even if the
    /// host observes the clock later. Other failures must occur before it.
    pub fn fallback(
        &mut self,
        binding: Binding<'_>,
        at: u64,
        reason: FallbackReason,
    ) -> Result<(), DecisionError> {
        self.check(binding, at, reason == FallbackReason::Timeout)?;
        self.state = State::Pending(Resolution::Fallback { at, reason });
        Ok(())
    }

    fn check(&self, binding: Binding<'_>, at: u64, timeout: bool) -> Result<(), DecisionError> {
        if binding != self.binding {
            return Err(DecisionError::WrongBinding);
        }
        if !matches!(self.state, State::Open) {
            return Err(DecisionError::AlreadyResolved);
        }
        let valid = if timeout {
            at == self.deadline
        } else {
            (self.opens..self.deadline).contains(&at)
        };
        if !valid {
            return Err(DecisionError::OutsideWindow);
        }
        Ok(())
    }

    /// Read a pending resolution for the host journal without applying it.
    pub fn pending(&self) -> Option<&Resolution<A>> {
        if let State::Pending(value) = &self.state {
            Some(value)
        } else {
            None
        }
    }

    /// Revalidate a journal entry against a regenerated window without
    /// consulting a participant. The domain must check the resulting effect.
    pub fn restore(
        &mut self,
        binding: Binding<'_>,
        recorded: Resolution<A>,
        allowed: impl FnOnce(&A) -> bool,
    ) -> Result<(), DecisionError> {
        match recorded {
            Resolution::Proposed { at, action } => self.propose(binding, at, action, allowed),
            Resolution::Fallback { at, reason } => self.fallback(binding, at, reason),
        }
    }

    /// Release once. Calling too early or too late leaves the pending state intact.
    pub fn take_effect(&mut self, tick: u64) -> Result<Resolution<A>, DecisionError> {
        if tick != self.effect_tick {
            return Err(DecisionError::WrongEffectTick);
        }
        match std::mem::replace(&mut self.state, State::Released) {
            State::Open => {
                self.state = State::Open;
                Err(DecisionError::Unresolved)
            }
            State::Released => Err(DecisionError::AlreadyReleased),
            State::Pending(value) => Ok(value),
        }
    }
}

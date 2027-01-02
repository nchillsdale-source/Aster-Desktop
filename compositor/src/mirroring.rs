// SPDX-License-Identifier: GPL-3.0-only

//! Resolve a complete output configuration before changing workspaces.
//! A mirror may be enumerated before its source, especially on another GPU.
use crate::utils::prelude::OutputExt;
use cosmic_comp_config::output::comp::OutputState;
use smithay::output::Output;

pub(crate) struct MirrorPlan(Vec<(Output, Output)>);

fn source(outputs: &[Output], name: &str) -> Option<Output> {
    let mut matches = outputs.iter().filter(|o| o.name() == name);
    let src = matches.next()?;
    (matches.next().is_none() && src.config().enabled == OutputState::Enabled).then(|| src.clone())
}

impl MirrorPlan {
    /// Test and apply use the same validation. Nothing is published here.
    pub(crate) fn resolve(outputs: &[Output]) -> anyhow::Result<Self> {
        let mut pairs = Vec::new();
        for output in outputs {
            if let OutputState::Mirroring(name) = &output.config().enabled {
                let src = source(outputs, name)
                    .ok_or_else(|| anyhow::anyhow!("Mirror needs one enabled source display"))?;
                pairs.push((output.clone(), src));
            }
        }
        Ok(Self(pairs))
    }

    pub(crate) fn source_for(&self, output: &Output) -> Option<Output> {
        self.0
            .iter()
            .find(|(mirror, _)| mirror == output)
            .map(|(_, src)| src.clone())
    }
}

/// Only for the retained settings after a physical topology change. A
/// surviving display must be able to show the desktop if its source was
/// unplugged. Do not silently rewrite an explicit settings request.
pub(crate) fn recover_orphans(outputs: &[Output]) {
    let orphans: Vec<_> = outputs
        .iter()
        .filter(|o| {
            matches!(&o.config().enabled,
                OutputState::Mirroring(name) if source(outputs, name).is_none())
        })
        .collect();
    for output in orphans {
        output.config_mut().enabled = OutputState::Enabled;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic_comp_config::output::comp::OutputConfig;
    use smithay::output::{PhysicalProperties, Subpixel};
    use std::cell::RefCell;

    fn head(name: &str, enabled: OutputState) -> Output {
        let output = Output::new(
            name.to_owned(),
            PhysicalProperties {
                size: (400, 240).into(),
                subpixel: Subpixel::Unknown,
                make: "Test".into(),
                model: name.into(),
                serial_number: String::new(),
            },
        );
        output.user_data().insert_if_missing(|| {
            RefCell::new(OutputConfig {
                enabled,
                ..Default::default()
            })
        });
        output
    }

    #[test]
    fn mirror_and_source_can_arrive_in_either_order() {
        let src = head("A", OutputState::Enabled);
        let copy = head("B", OutputState::Mirroring("A".into()));
        for outputs in [[copy.clone(), src.clone()], [src.clone(), copy.clone()]] {
            recover_orphans(&outputs);
            let plan = MirrorPlan::resolve(&outputs).unwrap();
            assert_eq!(plan.source_for(&copy).as_ref(), Some(&src));
            assert!(plan.source_for(&src).is_none());
            assert!(copy.mirroring().is_none());
        }
    }

    #[test]
    fn a_replacement_output_has_its_own_identity() {
        let old = head("A", OutputState::Enabled);
        let new = head("A", OutputState::Enabled);
        let copy = head("B", OutputState::Mirroring("A".into()));
        copy.set_mirroring(Some(old.clone()));
        let plan = MirrorPlan::resolve(&[copy.clone(), new.clone()]).unwrap();
        assert_eq!(plan.source_for(&copy).as_ref(), Some(&new));
        assert_eq!(copy.mirroring().as_ref(), Some(&old));
        assert!(MirrorPlan::resolve(&[copy, old, new]).is_err());
    }

    #[test]
    fn reject_a_bad_request_but_recover_an_unplugged_source() {
        let src = head("A", OutputState::Enabled);
        let copy = head("B", OutputState::Mirroring("A".into()));
        copy.set_mirroring(Some(src.clone()));
        let remaining = std::slice::from_ref(&copy);
        assert!(MirrorPlan::resolve(remaining).is_err());
        assert_eq!(copy.config().enabled, OutputState::Mirroring("A".into()));
        recover_orphans(remaining);
        assert_eq!(copy.config().enabled, OutputState::Enabled);
        assert!(
            MirrorPlan::resolve(remaining)
                .unwrap()
                .source_for(&copy)
                .is_none()
        );
    }

    #[test]
    fn disabled_self_and_chained_sources_are_not_independent_desktops() {
        let src = head("A", OutputState::Disabled);
        let copy = head("B", OutputState::Mirroring("A".into()));
        let chain = head("C", OutputState::Mirroring("B".into()));
        assert!(MirrorPlan::resolve(&[copy.clone(), src.clone()]).is_err());
        src.config_mut().enabled = OutputState::Enabled;
        assert!(MirrorPlan::resolve(&[chain, copy, src]).is_err());
        let cycle = head("A", OutputState::Mirroring("A".into()));
        assert!(MirrorPlan::resolve(&[cycle]).is_err());
    }
}

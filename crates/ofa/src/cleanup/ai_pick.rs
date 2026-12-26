//! Smart & AI-assisted item selection for Clean up.
//! Hard safety guardrails ensure AI suggestions can never tick Docker volumes,
//! containers, open checkouts, or computer-only items on phone requests.

use super::{MAX_PHONE_IDS, SystemEntry, Target, overview::clip};
use serde::Serialize;
use std::collections::{BTreeSet, HashSet};

const MAX_CANDIDATES_FOR_AI: usize = 120;
const MAX_SUMMARY_CHARS: usize = 180;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AiPickSource {
    Claude,
    Rules,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AiCandidate {
    pub index: usize,
    pub group: &'static str,
    pub label: String,
    pub bytes: u64,
    pub safe_auto: bool,
    pub default_ticked: bool,
    pub phone_eligible: bool,
    pub system: bool,
    pub open: bool,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct AiPickResult {
    pub indices: Vec<usize>,
    pub source: AiPickSource,
    pub summary: String,
}

/// Hard safety guardrail: never auto-select volumes, containers, running
/// containers to stop, metadata-only
/// prune tasks, unknown home caches, project artifacts that are not
/// [`super::caches::Cache::safe`], the administrator's sweeps, or checkouts
/// open in a terminal pane.
pub(crate) fn is_safe_auto(target: &Target, open: bool) -> bool {
    if open {
        return false;
    }
    match target {
        Target::BuildCache { .. } | Target::Image { .. } | Target::Workspace(_) => true,
        Target::Cache(cache) => cache.safe(),
        // Never logs, crash reports, core dumps or snapd's cache.
        Target::System(entry) => !matches!(entry, SystemEntry::Sweep { .. }),
        Target::Home(entry) => entry.ticked,
        Target::Remote(item) => !matches!(item, super::RemoteItem::DevCache { busy: true, .. }),
        Target::Container { .. }
        | Target::Prune(_)
        | Target::Running { .. }
        | Target::Volume { .. } => false,
    }
}

fn eligible_for(candidate: &AiCandidate, phone_only: bool) -> bool {
    candidate.safe_auto && (!phone_only || candidate.phone_eligible)
}

fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut val = bytes as f64;
    let mut unit = 0usize;
    while val >= 1024.0 && unit + 1 < UNITS.len() {
        val /= 1024.0;
        unit += 1;
    }
    format!("{val:.1} {}", UNITS[unit])
}

/// Deterministic safe fallback when Claude is unavailable or disabled.
pub(crate) fn rule_pick(candidates: &[AiCandidate], phone_only: bool) -> AiPickResult {
    let mut chosen: Vec<&AiCandidate> = candidates
        .iter()
        .filter(|c| eligible_for(c, phone_only))
        .collect();
    if phone_only && chosen.len() > MAX_PHONE_IDS {
        chosen.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.index.cmp(&b.index)));
        chosen.truncate(MAX_PHONE_IDS);
    }
    let mut indices: Vec<usize> = chosen.iter().map(|c| c.index).collect();
    indices.sort_unstable();
    indices.dedup();

    let total_bytes: u64 = chosen
        .iter()
        .fold(0u64, |acc, c| acc.saturating_add(c.bytes));
    let skipped_protected = candidates
        .iter()
        .filter(|c| !eligible_for(c, phone_only))
        .count();

    let summary = if indices.is_empty() {
        "No safe reclaimable items found to auto-select.".to_owned()
    } else if skipped_protected > 0 {
        format!(
            "Selected {} safe items ({}) while keeping {} protected or data-bearing items.",
            indices.len(),
            human_bytes(total_bytes),
            skipped_protected
        )
    } else {
        format!(
            "Selected {} safe reclaimable items totaling {}.",
            indices.len(),
            human_bytes(total_bytes)
        )
    };

    AiPickResult {
        indices,
        source: AiPickSource::Rules,
        summary,
    }
}

fn extract_json_object(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let unfenced = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|s| s.strip_suffix("```"))
        .map(str::trim)
        .unwrap_or(trimmed);
    let start = unfenced.find('{')?;
    let end = unfenced.rfind('}')?;
    (end >= start).then_some(&unfenced[start..=end])
}

fn parse_ai_response(
    raw: &str,
    eligible: &[&AiCandidate],
    phone_only: bool,
) -> Option<AiPickResult> {
    let json_text = extract_json_object(raw)?;
    let parsed: serde_json::Value = serde_json::from_str(json_text).ok()?;
    let ids_arr = parsed
        .get("pick")
        .or_else(|| parsed.get("ids"))
        .and_then(serde_json::Value::as_array)?;

    let allowed: HashSet<usize> = eligible.iter().map(|c| c.index).collect();
    let mut picked = BTreeSet::new();
    for entry in ids_arr {
        if let Some(id) = entry.as_u64().and_then(|v| usize::try_from(v).ok())
            && allowed.contains(&id)
        {
            picked.insert(id);
            if phone_only && picked.len() >= MAX_PHONE_IDS {
                break;
            }
        }
    }

    if picked.is_empty() && eligible.iter().any(|c| c.default_ticked && c.bytes > 0) {
        return None;
    }

    let indices: Vec<usize> = picked.into_iter().collect();
    let bytes: u64 = eligible
        .iter()
        .filter(|c| indices.binary_search(&c.index).is_ok())
        .fold(0u64, |acc, c| acc.saturating_add(c.bytes));

    let raw_summary = parsed
        .get("summary")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let summary = if raw_summary.is_empty() {
        format!(
            "AI selected {} items totaling {}.",
            indices.len(),
            human_bytes(bytes)
        )
    } else {
        crate::assist::sanitize(raw_summary, MAX_SUMMARY_CHARS).text
    };

    Some(AiPickResult {
        indices,
        source: AiPickSource::Claude,
        summary,
    })
}

/// Uses Claude (injected `ask_fn`) on eligible items, with hard safety filtering
/// and deterministic fallback when Claude is unavailable or output is invalid.
pub(crate) fn pick_with(
    candidates: &[AiCandidate],
    phone_only: bool,
    model: &str,
    ask_fn: impl FnOnce(&str, &str, &str) -> crate::assist::Result<String>,
) -> AiPickResult {
    let mut eligible: Vec<&AiCandidate> = candidates
        .iter()
        .filter(|c| eligible_for(c, phone_only))
        .collect();
    if eligible.is_empty() {
        return rule_pick(candidates, phone_only);
    }

    eligible.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.index.cmp(&b.index)));
    let payload_items: Vec<serde_json::Value> = eligible
        .iter()
        .take(MAX_CANDIDATES_FOR_AI)
        .map(|c| {
            serde_json::json!({
                "id": c.index,
                "group": c.group,
                "label": clip(&c.label),
                "size": human_bytes(c.bytes),
                "default": c.default_ticked,
                "system": c.system,
                "note": c.reason.as_deref().map(clip),
            })
        })
        .collect();

    let system_prompt = "You are OFA's disk clean-up assistant. Select safe, regenerable clutter items (build caches, old snap revisions, apt archives, merged worktrees, unused images, archived journals) from the untrusted JSON list. Prefer high-space safe items and omit anything uncertain. Respond ONLY with strict JSON: {\"pick\":[id,...],\"summary\":\"one short sentence\"}.";
    let user_payload = serde_json::json!({
        "phone_only": phone_only,
        "candidates": payload_items,
    })
    .to_string();

    match ask_fn(model, system_prompt, &user_payload) {
        Ok(answer) => parse_ai_response(&answer, &eligible, phone_only)
            .unwrap_or_else(|| rule_pick(candidates, phone_only)),
        Err(_) => rule_pick(candidates, phone_only),
    }
}

/// Live AI auto-select entry point; runs Claude when `enabled_model` is `Some`
/// (i.e. assistant enabled), otherwise uses deterministic safety rules.
/// Safe to call off UI thread (HTTP worker or background executor).
pub(crate) fn pick(
    candidates: &[AiCandidate],
    phone_only: bool,
    enabled_model: Option<&str>,
) -> AiPickResult {
    match enabled_model {
        Some(model) => pick_with(candidates, phone_only, model, crate::assist::run),
        None => rule_pick(candidates, phone_only),
    }
}

//! Live access to the Plan stage: the workshop sequence it shows, the tools
//! of the workshop and the progress of each step.
use super::*;
use serde_json::{Value, json};

/// The steps of the Plan stage for one model, worked out as the stage does:
/// from the cut list of the visible parts, the routed edges, the joints and
/// the finishing of the whole project.
pub(in crate::app) struct AgentPlan {
    steps: Vec<Step>,
    duration: time_estimates::Duration,
    /// What the stage shows in place of the cut list, for example when no
    /// visible part has a stock material yet.
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum PlanWith {
    ShopTools,
    IdealTools,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OptionArgs {
    plan_with: Option<PlanWith>,
    tools: Option<BTreeMap<ShopTool, bool>>,
    current_step: Option<PlanStep>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgressArgs {
    step: PlanStep,
    done: bool,
}

fn step_name(step: PlanStep) -> &'static str {
    match step {
        PlanStep::Stock => "stock",
        PlanStep::Cut => "cut",
        PlanStep::Rout => "rout",
        PlanStep::Join => "join",
        PlanStep::Assemble => "assemble",
        PlanStep::Finish => "finish",
    }
}

fn round1(value: f64) -> f64 {
    (value * 10.).round() / 10.
}

impl AgentPlan {
    pub(in crate::app) fn compute(
        model: &Model,
        catalog: &stock_settings::Settings,
        layout: crate::cutting_layout::Settings,
        recipe: &time_estimates::Settings,
        joinery_rates: &time_estimates::JoineryRates,
        router_rates: time_estimates::RouterRates,
        units: benchup_core::UnitSettings,
    ) -> Self {
        let view = cutting_view::compute(model, &BTreeSet::new(), layout);
        let mut steps = steps(model, view.as_ref().ok(), catalog, joinery_rates, router_rates, units);
        let (duration, finishing) = time_estimates::EstimateCache::single_use().plan_timing(
            model,
            catalog,
            recipe,
            joinery_rates,
            &router_rates,
        );
        if !finishing.is_empty() {
            steps.push(Step { kind: PlanStep::Finish, rows: finishing });
        }
        Self { steps, duration, note: view.err() }
    }

    /// A step the plan shows; the others have nothing to do in this project.
    fn step(&self, step: PlanStep) -> Result<(), String> {
        if self.steps.iter().any(|shown| shown.kind == step) {
            return Ok(());
        }
        let name = step_name(step);
        if self.steps.is_empty() {
            return Err(format!("The plan has no steps yet, so it has no {name} step"));
        }
        let shown: Vec<_> = self.steps.iter().map(|shown| step_name(shown.kind)).collect();
        Err(format!("The plan has no {name} step; its steps are {}", shown.join(", ")))
    }

    fn progress_json(&self, progress: &BTreeMap<PlanStep, bool>) -> Value {
        let done = self.steps.iter().filter(|step| progress.get(&step.kind) == Some(&true)).count();
        json!({"done": done, "total": self.steps.len()})
    }

    fn workshop_json(&self, options: &Preferences, progress: &BTreeMap<PlanStep, bool>) -> Value {
        let guided = options.guided();
        let required: BTreeSet<ShopTool> =
            self.steps.iter().flat_map(|step| step.tools(guided).iter().copied()).collect();
        let missing: Vec<ShopTool> = required.difference(&options.available).copied().collect();
        // The steps the stage's toolbar counts as waiting for a tool.
        let blocked = self
            .steps
            .iter()
            .filter(|step| progress.get(&step.kind) != Some(&true))
            .filter(|step| step.tools(guided).iter().any(|tool| !options.available.contains(tool)))
            .count();
        json!({
            // Null in a workspace that still has a manually chosen cut method.
            "plan_with": options.ideal_tools.map(|ideal| if ideal { "ideal_tools" } else { "shop_tools" }),
            "guided_cut": guided,
            "available_tools": options.available,
            "required_tools": required,
            "missing_tools": missing,
            "steps_missing_tools": blocked,
        })
    }

    /// The step the stage shows: the saved one, or the first when the plan no longer has it.
    fn current_step(&self, options: &Preferences) -> Option<PlanStep> {
        let saved = self.steps.iter().find(|step| step.kind == options.step);
        saved.or(self.steps.first()).map(|step| step.kind)
    }

    pub(in crate::app) fn report(&self, options: &Preferences, progress: &BTreeMap<PlanStep, bool>) -> Value {
        let guided = options.guided();
        let steps: Vec<Value> = self
            .steps
            .iter()
            .map(|step| {
                let tools: Vec<Value> = step
                    .tools(guided)
                    .iter()
                    .map(|tool| json!({"tool": tool, "name": tool.title(), "available": options.available.contains(tool)}))
                    .collect();
                json!({
                    "step": step.kind,
                    "title": step.title(),
                    "done": progress.get(&step.kind) == Some(&true),
                    "instruction": step.instruction(guided),
                    "tools": tools,
                    "lines": step.rows,
                })
            })
            .collect();
        let mut out = json!({
            "ok": true,
            "steps": steps,
            "progress": self.progress_json(progress),
            "time": {"work_minutes": round1(self.duration.work), "wait_minutes": round1(self.duration.wait)},
            "workshop": self.workshop_json(options, progress),
            "current_step": self.current_step(options),
        });
        if let Some(note) = &self.note {
            out["note"] = json!(note);
        }
        out
    }

    /// Applies the workshop options an agent passed and answers with all of them.
    pub(in crate::app) fn set_options(
        &self,
        options: &mut Preferences,
        progress: &BTreeMap<PlanStep, bool>,
        arguments: Value,
    ) -> Result<Value, String> {
        let args: OptionArgs = serde_json::from_value(arguments).map_err(|error| error.to_string())?;
        if args.plan_with.is_none() && args.tools.as_ref().is_none_or(BTreeMap::is_empty) && args.current_step.is_none() {
            return Err("Pass at least one option to change; get_plan returns the options in use".into());
        }
        let mut next = options.clone();
        if let Some(mode) = args.plan_with {
            next.ideal_tools = Some(matches!(mode, PlanWith::IdealTools));
        }
        for (tool, available) in args.tools.into_iter().flatten() {
            if available {
                next.available.insert(tool);
            } else {
                next.available.remove(&tool);
            }
        }
        if let Some(step) = args.current_step {
            self.step(step)?;
            // Like a click in the Steps list, which also leaves the tools view.
            next.step = step;
            next.tools_view = false;
        }
        *options = next;
        Ok(json!({
            "ok": true,
            "workshop": self.workshop_json(options, progress),
            "current_step": self.current_step(options),
        }))
    }

    /// Marks a step done or not done in `progress`, the project's own record.
    pub(in crate::app) fn set_progress(
        &self,
        progress: &mut BTreeMap<PlanStep, bool>,
        arguments: Value,
    ) -> Result<Value, String> {
        let args: ProgressArgs = serde_json::from_value(arguments).map_err(|error| error.to_string())?;
        self.step(args.step)?;
        if args.done {
            progress.insert(args.step, true);
        } else {
            progress.remove(&args.step);
        }
        Ok(json!({"ok": true, "step": args.step, "done": args.done, "progress": self.progress_json(progress)}))
    }
}

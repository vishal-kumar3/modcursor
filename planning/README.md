# Planning

This directory holds feature discussions, approved feature plans, and implementation status.
It contains planning data, not a claim that the planned features are implemented.

## Structure

- `STATUS.md` — current implementation state and links to active feature plans.
- `features/` — one named markdown file per feature or discussion.
- Larger discussions may become `features/<feature-name>/` directories.

## Feature lifecycle

1. Start or continue a discussion in `features/<feature-name>.md`.
2. Keep rough ideas, alternatives, open decisions, dependencies, and acceptance criteria there.
3. When a plan is approved, change its state to **Approved** and retain the approved plan in
   the same named file. Do not replace discussion with implementation code or create a duplicate
   implementation plan.
4. Update `STATUS.md` with the feature name, state, planning-file link, and implementation state.
5. Once complete, keep the plan as historical context and mark it **Complete**.

Feature names used in `STATUS.md` must match the markdown filename without the `.md` suffix.

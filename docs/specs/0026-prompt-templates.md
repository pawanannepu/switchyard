# 0026. Prompt templates

**Date**: 2026-12-12
**Status**: In Progress

## Summary

Each project keeps saved prompts with variables written as `{{name}}` (or `{{name:default}}`). Starting a task from a template asks for the variables, shows the finished prompt, and opens New task with it, where you pick one agent or several to compare. Every template is a palette command.

## Requirements

- **AC-1**: Migration 11 adds spec 0002's `prompt_template` table (`id` `tpl_`, `project_id`, `name`, `body`, `variables` JSON, timestamps, `UNIQUE(project_id, name)`) and `task.template_id`.
- **AC-2**: `template.list { project_id? }`, `template.save { project_id, template_id?, name, body }` (name 1 to 80 characters, body at most 100 KiB; the variables are parsed from the body and stored), `template.delete { template_id }`.
- **AC-3**: Variables are `{{name}}` or `{{name:default}}`, names of letters, digits, `_` and `-`; the same name twice is one variable. Filling replaces every occurrence; an unfilled variable with no default blocks starting.
- **AC-4**: `task.create` with `template_id` records it on the task (`task.template_id`).
- **AC-5**: Project settings has a Templates section (add, edit, delete); the palette has "Start from template: <project> / <name>" for every template, opening the fill dialog, then New task prefilled (agents and models chosen there, so a template can start a comparison).

## Build plan

1. Migration 11, store methods, `template.*`, `task.template_id` on create. (AC-1, AC-2, AC-4)
2. Variable parsing (engine and UI). (AC-3)
3. Templates section, fill dialog, palette commands. (AC-5)

-- One valid row in every table the guard suite exercises (SQLite spec §13), parents first.
-- IDs are 16 identical bytes: X'01010101010101010101010101010101' is workspace 01, and so on.
INSERT INTO workspaces (id, name, created_at) VALUES (X'01010101010101010101010101010101', 'Main', '2026-11-30T09:00:00.000Z');
INSERT INTO repositories (id, path, created_at) VALUES (X'02020202020202020202020202020202', '/work/app', '2026-11-30T09:00:00.000Z');
INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
  VALUES (X'03030303030303030303030303030303', X'01010101010101010101010101010101', X'02020202020202020202020202020202', 'App', 'app', '2026-11-30T09:00:00.000Z');
INSERT INTO environments (id, project_id, name, kind, created_at) VALUES (X'04040404040404040404040404040404', X'03030303030303030303030303030303', 'production', 'production', '2026-11-30T09:00:00.000Z');
INSERT INTO jobs (id, kind, project_id, state, input_hash, input, correlation_id, created_at)
  VALUES (X'05050505050505050505050505050505', 'pipeline_run', X'03030303030303030303030303030303', 'running', 'sha256:in', '{}', X'50505050505050505050505050505050', '2026-11-30T09:00:00.000Z');
INSERT INTO jobs (id, kind, project_id, environment_id, state, input_hash, input, correlation_id, created_at)
  VALUES (X'06060606060606060606060606060606', 'deployment', X'03030303030303030303030303030303', X'04040404040404040404040404040404', 'running', 'sha256:in', '{}', X'60606060606060606060606060606060', '2026-11-30T09:00:00.000Z');
INSERT INTO jobs (id, kind, state, input_hash, input, correlation_id, created_at)
  VALUES (X'07070707070707070707070707070707', 'discovery', 'running', 'sha256:in', '{}', X'70707070707070707070707070707070', '2026-11-30T09:00:00.000Z');
INSERT INTO pipeline_runs (id, project_id, number, trigger_type, commit_sha, config_hash, pipeline_name, state, created_at)
  VALUES (X'05050505050505050505050505050505', X'03030303030303030303030303030303', 1, 'manual', 'a1b2c3d', 'sha256:cfg', 'main', 'running', '2026-11-30T09:00:00.000Z');
INSERT INTO releases (id, project_id, rid, run_id, commit_sha, config_hash, dependencies_hash, catalogue_version,
    digest, digest_kind, platform, resolved_images, smoke_test, author, created_at)
  VALUES (X'08080808080808080808080808080808', X'03030303030303030303030303030303', '42', X'05050505050505050505050505050505', 'a1b2c3d', 'sha256:cfg', 'sha256:deps', '2026.11.1',
    'sha256:img', 'image_id', 'linux/amd64', '{}', 'passed', 'local-user', '2026-11-30T09:00:00.000Z');
INSERT INTO readiness_reports (id, project_id, environment_id, release_id, report, report_hash,
    passed, failed, warning, not_run, unknown, blocking, created_at)
  VALUES (X'09090909090909090909090909090909', X'03030303030303030303030303030303', X'04040404040404040404040404040404', X'08080808080808080808080808080808', '{}', 'sha256:r', 1, 0, 0, 0, 0, 0, '2026-11-30T09:00:00.000Z');
INSERT INTO deployment_diffs (id, project_id, environment_id, to_release_id, diff, diff_hash, created_at)
  VALUES (X'0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a', X'03030303030303030303030303030303', X'04040404040404040404040404040404', X'08080808080808080808080808080808', '{}', 'sha256:d', '2026-11-30T09:00:00.000Z');
INSERT INTO approvals (id, subject_type, subject_id, bindings, binding_hash, state, requested_at)
  VALUES (X'0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b', 'deployment', X'06060606060606060606060606060606', '{}', 'sha256:b', 'pending', '2026-11-30T09:00:00.000Z');
INSERT INTO deployments (id, project_id, environment_id, release_id, kind, method, state, approval_id, created_at)
  VALUES (X'06060606060606060606060606060606', X'03030303030303030303030303030303', X'04040404040404040404040404040404', X'08080808080808080808080808080808', 'deploy', 'compose', 'queued', X'0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b', '2026-11-30T09:00:00.000Z');
INSERT INTO deployment_steps (id, deployment_id, seq, key, outcome, started_at, finished_at)
  VALUES (X'0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c', X'06060606060606060606060606060606', 1, 'lock', 'succeeded', '2026-11-30T09:00:00.000Z', '2026-11-30T09:00:00.000Z');
INSERT INTO state_transitions (id, entity_type, entity_id, to_state, correlation_id, at)
  VALUES (X'0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d', 'job', X'05050505050505050505050505050505', 'running', X'50505050505050505050505050505050', '2026-11-30T09:00:00.000Z');
INSERT INTO audit_logs (seq, id, ts, actor, action, data, prev_hash, hash)
  VALUES (1, X'0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e', '2026-11-30T09:00:00.000Z', 'local-user', 'project.add', '{}', zeroblob(32), zeroblob(32));
INSERT INTO audit_checkpoints (id, pruned_through_seq, last_hash, created_at) VALUES (X'0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f', 0, zeroblob(32), '2026-11-30T09:00:00.000Z');
INSERT INTO servers (id, label, host, created_at) VALUES (X'10101010101010101010101010101010', 'prod-vps', 'prod.example.com', '2026-11-30T09:00:00.000Z');
INSERT INTO server_host_keys (id, server_id, key_type, fingerprint_sha256, public_key, trusted_at, trusted_by_operation)
  VALUES (X'11111111111111111111111111111111', X'10101010101010101010101010101010', 'ssh-ed25519', 'SHA256:abc', 'ssh-ed25519 AAAA', '2026-11-30T09:00:00.000Z', X'71717171717171717171717171717171');
INSERT INTO change_plans (id, server_id, template, template_version, purpose, based_on_inspection_hash, plan_hash, state, created_at)
  VALUES (X'12121212121212121212121212121212', X'10101010101010101010101010101010', 'prepare-ubuntu', '1', 'Prepare the server', 'sha256:i', 'sha256:p', 'draft', '2026-11-30T09:00:00.000Z');
INSERT INTO change_plan_steps (id, plan_id, seq, key, description, action, params, commands_preview, privileged, risk)
  VALUES (X'13131313131313131313131313131313', X'12121212121212121212121212121212', 1, 'user', 'Create the deploy user', 'ensure_user', '{}', '[]', 1, 'low');
INSERT INTO change_plan_step_runs (id, step_id, job_id, outcome, started_at, finished_at)
  VALUES (X'14141414141414141414141414141414', X'13131313131313131313131313131313', X'07070707070707070707070707070707', 'succeeded', '2026-11-30T09:00:00.000Z', '2026-11-30T09:00:00.000Z');
INSERT INTO migration_records (id, environment_id, deployment_id, migration, tool, risk, event, at)
  VALUES (X'15151515151515151515151515151515', X'04040404040404040404040404040404', X'06060606060606060606060606060606', 'add_status_to_orders', 'artisan', 'safe', 'applied', '2026-11-30T09:00:00.000Z');
INSERT INTO config_approvals (id, project_id, config_hash, sensitive_changes, approved_at)
  VALUES (X'16161616161616161616161616161616', X'03030303030303030303030303030303', 'sha256:cfg', '[]', '2026-11-30T09:00:00.000Z');
INSERT INTO compatibility_reports (id, project_id, level, config_hash, catalogue_version, targets,
    passed, failed, warning, not_run, unknown, created_at)
  VALUES (X'17171717171717171717171717171717', X'03030303030303030303030303030303', 1, 'sha256:cfg', '2026.11.1', '{}', 1, 0, 0, 0, 0, '2026-11-30T09:00:00.000Z');
INSERT INTO compatibility_checks (id, report_id, check_id, status, message)
  VALUES (X'18181818181818181818181818181818', X'17171717171717171717171717171717', 'php.version', 'passed', 'PHP 8.4 is supported');
INSERT INTO project_profile_versions (id, project_id, job_id, dirty, engine_version, pack_versions,
    catalogue_version, facts, proposal, requires_confirmation, created_at)
  VALUES (X'19191919191919191919191919191919', X'03030303030303030303030303030303', X'07070707070707070707070707070707', 0, '0.1.0', '{}', '2026.11.1', '{}', '{}', '[]', '2026-11-30T09:00:00.000Z');

// Generated from schemas/veltrix/v1 by packages/config-types/scripts/generate.mjs. Do not edit.

/**
 * The confirmed application profile and process model (PRD §13.3, FR-22, FR-27). Values only; detection provenance lives in the engine database.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "Project".
 */
export type Project = {
  $schema?: CommonSchemaRef;
  /**
   * Version of the schema this file follows. Integer, increases by one for every schema change (see the schemas specification §4).
   */
  schema_version: 1;
  /**
   * Display name of the project.
   */
  name: string;
  /**
   * Lower-case identifier: stage IDs, process names, service names, environment names, target names.
   */
  slug?: string;
  /**
   * App directory inside the repository, for monorepos. Default: the repository root.
   */
  root?: string;
  app: {
    language: "php" | "node";
    framework:
      | "laravel"
      | "php-generic"
      | "express"
      | "fastify"
      | "nestjs"
      | "koa"
      | "node-generic"
      | "nextjs"
      | "nuxt"
      | "vite-static"
      | "astro-static"
      | "static-generic";
    /**
     * server: long-running web process; ssr: framework production server; static: files served by Caddy, no app process (FR-27).
     */
    type: "server" | "ssr" | "static";
  };
  package_managers?: {
    php?: "composer";
    /**
     * Frozen-lockfile installs are always used. Bun is R2.
     */
    node?: "npm" | "pnpm" | "yarn";
  };
  build?: {
    /**
     * "generated" uses the VELTRIX template (recorded in templates.lock). Otherwise a path to the user's own Dockerfile.
     */
    dockerfile?: "generated" | CommonRelativePath;
    /**
     * Frontend asset build for server apps (e.g. Laravel + Vite).
     */
    frontend?: {
      script: string;
    };
    /**
     * Node build script for ssr and static apps.
     */
    script?: string;
    /**
     * Path relative to the project root, using forward slashes. Must not escape the project (semantic rule G001).
     */
    static_output?: string;
  };
  processes: {
    web?: ProjectWebProcess;
    /**
     * @maxItems 20
     */
    workers?:
      | []
      | [ProjectWorker]
      | [ProjectWorker, ProjectWorker]
      | [ProjectWorker, ProjectWorker, ProjectWorker]
      | [ProjectWorker, ProjectWorker, ProjectWorker, ProjectWorker]
      | [ProjectWorker, ProjectWorker, ProjectWorker, ProjectWorker, ProjectWorker]
      | [ProjectWorker, ProjectWorker, ProjectWorker, ProjectWorker, ProjectWorker, ProjectWorker]
      | [ProjectWorker, ProjectWorker, ProjectWorker, ProjectWorker, ProjectWorker, ProjectWorker, ProjectWorker]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ]
      | [
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker,
          ProjectWorker
        ];
    scheduler?: ProjectScheduler;
    /**
     * @maxItems 20
     */
    release_tasks?:
      | []
      | [ProjectReleaseTask]
      | [ProjectReleaseTask, ProjectReleaseTask]
      | [ProjectReleaseTask, ProjectReleaseTask, ProjectReleaseTask]
      | [ProjectReleaseTask, ProjectReleaseTask, ProjectReleaseTask, ProjectReleaseTask]
      | [ProjectReleaseTask, ProjectReleaseTask, ProjectReleaseTask, ProjectReleaseTask, ProjectReleaseTask]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ]
      | [
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask,
          ProjectReleaseTask
        ];
  };
  /**
   * Security settings for the project's own files (E18-07).
   */
  security?: {
    secret_scan?: {
      /**
       * Paths whose pre-build secret scan findings are intended (test certificates, example keys). Their findings are still listed, marked as ignored, and never block. Adding one is a security-sensitive change (Engine Service Specification §6.5).
       *
       * @maxItems 100
       */
      ignore?: CommonGlobPattern[];
    };
  };
  /**
   * Database migration tool. Destructive-change analysis is Laravel-only in the MVP; other tools are 'risk unknown – review required' (FR-27).
   */
  migrations?: {
    tool: "none" | "laravel" | "prisma" | "typeorm" | "knex" | "sequelize" | "drizzle" | "custom";
    /**
     * Lower-case identifier: stage IDs, process names, service names, environment names, target names.
     */
    release_task?: string;
    /**
     * Where migration files live, for the deployment diff.
     */
    paths?: CommonRelativePath[];
  };
};
/**
 * Optional link to the published schema, for editor autocompletion. Ignored by the engine.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonSchemaRef".
 */
export type CommonSchemaRef = string;
/**
 * Path relative to the project root, using forward slashes. Must not escape the project (semantic rule G001).
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonRelativePath".
 */
export type CommonRelativePath = string;
/**
 * Overrides the image's default command.
 *
 * @minItems 1
 */
export type CommonArgv = [string, ...string[]];
/**
 * Lower-case identifier: stage IDs, process names, service names, environment names, target names.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonIdentifier".
 */
export type CommonIdentifier = string;
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonDescription".
 */
export type CommonDescription = string;
/**
 * A command as an argument list. Not run through a shell.
 *
 * @minItems 1
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonArgv".
 */
export type CommonArgv1 = [string, ...string[]];
/**
 * Glob such as src/** or *.php, relative to the project root.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonGlobPattern".
 */
export type CommonGlobPattern = string;
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "DependenciesService".
 */
export type DependenciesService = {
  /**
   * Lower-case identifier: stage IDs, process names, service names, environment names, target names.
   */
  name: string;
  engine: "mysql" | "mariadb" | "postgresql" | "redis" | "sqlite";
  version: CommonExactVersion;
  role: "primary_database" | "database" | "cache" | "queue" | "session";
  /**
   * true: VELTRIX runs it as a container next to the app. false: an existing service the user registers per environment (connection details are environment secrets).
   */
  managed?: boolean;
  update_policy?: "patch" | "manual";
};
/**
 * An exact version known to the catalogue, e.g. 8.4, 22, 8.4.2.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonExactVersion".
 */
export type CommonExactVersion = string;
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineTrigger".
 */
export type PipelineTrigger =
  | {
      type?: "manual";
    }
  | {
      type?: "git_poll";
      remote?: string;
      branches: PipelineBranchList;
      /**
       * Duration such as 30s, 5m, 1h or 1h30m.
       */
      interval?: string;
    }
  | {
      type?: "git_hook";
      /**
       * @minItems 1
       */
      events: ["post-commit" | "post-merge" | "pre-push", ...("post-commit" | "post-merge" | "pre-push")[]];
      branches?: PipelineBranchList;
    }
  | {
      type?: "schedule";
      /**
       * Five-field cron expression in local time. Best effort: fires only while the computer and engine are running (FR-23).
       */
      cron: string;
      ref?: string;
      catch_up?: "none" | "once";
    };
/**
 * Branch names or globs (main, release/*).
 *
 * @minItems 1
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineBranchList".
 */
export type PipelineBranchList = [string, ...string[]];
export type CommonImageRef = {
  [k: string]: unknown;
};
export type CommonImageRef1 = string;
/**
 * Duration such as 30s, 5m, 1h or 1h30m.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonDuration".
 */
export type CommonDuration = string;
/**
 * local in v1. remote is R2 and needs schema_version 2.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineRunner".
 */
export type PipelineRunner = "local";
/**
 * Environment variable or secret name.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonEnvVarName".
 */
export type CommonEnvVarName = string;
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineStage".
 */
export type PipelineStage = {
  type:
    | "dependency_install"
    | "static_analysis"
    | "test"
    | "vulnerability_audit"
    | "custom"
    | "static_build"
    | "compatibility_check"
    | "image_build"
    | "deployment"
    | "manual_approval";
} & PipelineStage1;
export type PipelineStage1 =
  | PipelineCommandStage
  | PipelineStaticBuildStage
  | PipelineCompatibilityStage
  | PipelineImageBuildStage
  | PipelineDeploymentStage
  | PipelineApprovalStage;
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineCommandStage".
 */
export type PipelineCommandStage = PipelineStageBase &
  PipelineContainerStageBase & {
    type?: "dependency_install" | "static_analysis" | "test" | "vulnerability_audit" | "custom";
  };
/**
 * A command run with /bin/sh -ec inside the job container.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonShellCommand".
 */
export type CommonShellCommand = string;
/**
 * A secret name, or an object to mount it as a file.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineStageSecret".
 */
export type PipelineStageSecret =
  | CommonEnvVarName
  | {
      name: CommonEnvVarName;
      as?: "env" | "file";
    };
/**
 * Builds a static site or SPA and records the output as a digest-verified archive (FR-27).
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineStaticBuildStage".
 */
export type PipelineStaticBuildStage = PipelineStageBase &
  PipelineContainerStageBase & {
    type?: "static_build";
    output: CommonRelativePath;
  };
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineCompatibilityStage".
 */
export type PipelineCompatibilityStage = PipelineStageBase & {
  type?: "compatibility_check";
  level: 1 | 2;
  /**
   * Versions to test against instead of dependencies.json selections, e.g. {"php": "8.5"}.
   */
  targets?: {
    php?: CommonExactVersion;
    node?: CommonExactVersion;
  };
  /**
   * Level 2 only: test commands. Defaults to the pack's test command.
   */
  commands?: CommonShellCommand[];
  retry?: PipelineRetry;
  resources?: PipelineResources;
};
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineImageBuildStage".
 */
export type PipelineImageBuildStage = PipelineStageBase & {
  type?: "image_build";
  /**
   * Default: project.json build.dockerfile.
   */
  dockerfile?: "generated" | CommonRelativePath;
  /**
   * Path relative to the project root, using forward slashes. Must not escape the project (semantic rule G001).
   */
  context?: string;
  target?: string;
  /**
   * Pipeline secrets exposed as BuildKit secret mounts. Never build args (PRD §17.3).
   */
  build_secrets?: CommonEnvVarName[];
  sbom?: boolean;
  retry?: PipelineRetry;
  resources?: PipelineResources;
};
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineDeploymentStage".
 */
export type PipelineDeploymentStage = PipelineStageBase & {
  type?: "deployment";
  /**
   * Lower-case identifier: stage IDs, process names, service names, environment names, target names.
   */
  environment: string;
  /**
   * Lower-case identifier: stage IDs, process names, service names, environment names, target names.
   */
  release_from?: string;
};
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineApprovalStage".
 */
export type PipelineApprovalStage = PipelineStageBase & {
  type?: "manual_approval";
  approval?: {
    required?: number;
    /**
     * allowed_when_solo: the person who started the run may approve only when they are the project's only member (always true in the MVP).
     */
    self_approval?: "allowed" | "allowed_when_solo" | "forbidden";
    instructions?: CommonDescription;
  };
};
/**
 * One deployment environment (FR-07, FR-16, FR-20, FR-21). Non-secret values, secret NAMES and a deploy-target NAME only. Never server addresses, credentials or secret values (PRD §13.8 rule 5).
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "Environment".
 */
export type Environment = {
  $schema?: CommonSchemaRef;
  /**
   * Version of the schema this file follows. Integer, increases by one for every schema change (see the schemas specification §4).
   */
  schema_version: 1;
  /**
   * Lower-case identifier: stage IDs, process names, service names, environment names, target names.
   */
  name: string;
  /**
   * Sets the default policies (schemas specification §6.4).
   */
  kind: "local" | "development" | "testing" | "staging" | "production";
  /**
   * Lower-case identifier: stage IDs, process names, service names, environment names, target names.
   */
  target: string;
  deploy: {
    /**
     * compose: Docker Compose by digest (primary). release_directory: Laravel without containers. static: archive served by Caddy.
     */
    method: "compose" | "release_directory" | "static";
    /**
     * Absolute path on the server. Default /srv/veltrix/<slug>/<environment> (compose, static) or /var/www/<slug> (release_directory).
     */
    app_root?: string;
    /**
     * Lower-case identifier: stage IDs, process names, service names, environment names, target names.
     */
    promote_from?: string;
    keep_releases?: number;
  };
  /**
   * Public domain names of the app in this environment. Allowed: these describe the app, not a server.
   *
   * @maxItems 20
   */
  domains?:
    | []
    | [EnvironmentDomain]
    | [EnvironmentDomain, EnvironmentDomain]
    | [EnvironmentDomain, EnvironmentDomain, EnvironmentDomain]
    | [EnvironmentDomain, EnvironmentDomain, EnvironmentDomain, EnvironmentDomain]
    | [EnvironmentDomain, EnvironmentDomain, EnvironmentDomain, EnvironmentDomain, EnvironmentDomain]
    | [EnvironmentDomain, EnvironmentDomain, EnvironmentDomain, EnvironmentDomain, EnvironmentDomain, EnvironmentDomain]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ]
    | [
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain,
        EnvironmentDomain
      ];
  proxy?: {
    engine?: "caddy" | "nginx";
    /**
     * acme_http01 (MVP). acme_dns01 is R2. none for local or internal environments only (semantic rule E010).
     */
    tls?: "acme_http01" | "none";
    /**
     * Environment variable or secret name.
     */
    acme_email_secret?: string;
  };
  /**
   * Non-secret environment variables. A name must not also appear in secrets (semantic rule E003).
   */
  variables?: {
    [k: string]: string | number | boolean;
  };
  /**
   * Names of secrets whose values live in the vault for this environment.
   *
   * @maxItems 500
   */
  secrets?: EnvironmentSecretDeclaration[];
  /**
   * Per-environment overrides of project.json processes.
   */
  processes?: {
    workers?: {
      [k: string]: {
        count?: number;
      };
    };
    scheduler?: {
      enabled?: boolean;
    };
    health_check?: CommonHealthCheck;
    resources?: {
      memory_mb?: number;
      cpus?: number;
    };
  };
  /**
   * Per-environment settings for services in dependencies.json.
   */
  services?: {
    [k: string]: {
      /**
       * Environment variable or secret name.
       */
      connection_secret?: string;
      backup?: EnvironmentBackupPolicy;
    };
  };
  policies?: EnvironmentPolicies;
};
/**
 * What a readiness result does to the deployment.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "EnvironmentCheckPolicy".
 */
export type EnvironmentCheckPolicy = "block" | "warn" | "ignore";
/**
 * Version of the schema this file follows. Integer, increases by one for every schema change (see the schemas specification §4).
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonSchemaVersion".
 */
export type CommonSchemaVersion = number;
/**
 * A version constraint in the ecosystem's own syntax (Composer or npm semver), e.g. ^8.3, >=20 <23, 8.4.*
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonVersionConstraint".
 */
export type CommonVersionConstraint = string;

export interface VeltrixConfigFiles {
  Project?: Project;
  Dependencies?: Dependencies;
  Pipeline?: Pipeline;
  Environment?: Environment;
  TemplatesLock?: TemplatesLock;
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "ProjectWebProcess".
 */
export interface ProjectWebProcess {
  command?: CommonArgv;
  port: number;
  health_check?: CommonHealthCheck;
  /**
   * Whether the app can run two versions side by side during the switch. If false, VELTRIX states a short restart before approval (PRD §16.3 step 9).
   */
  zero_downtime?: boolean;
}
/**
 * HTTP health check for a web process.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "CommonHealthCheck".
 */
export interface CommonHealthCheck {
  path?: string;
  /**
   * @minItems 1
   */
  expected_status?: [number, ...number[]];
  /**
   * Duration such as 30s, 5m, 1h or 1h30m.
   */
  timeout?: string;
  /**
   * Duration such as 30s, 5m, 1h or 1h30m.
   */
  interval?: string;
  retries?: number;
  /**
   * Duration such as 30s, 5m, 1h or 1h30m.
   */
  start_period?: string;
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "ProjectWorker".
 */
export interface ProjectWorker {
  name: CommonIdentifier;
  description?: CommonDescription;
  command: CommonArgv1;
  count?: number;
  queues?: string[];
  /**
   * How long a worker gets to finish its current job on restart.
   */
  stop_grace?: string;
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "ProjectScheduler".
 */
export interface ProjectScheduler {
  /**
   * process: a long-running scheduler (e.g. artisan schedule:work); cron: the command runs every minute from a timer.
   */
  mode: "process" | "cron";
  command: CommonArgv1;
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "ProjectReleaseTask".
 */
export interface ProjectReleaseTask {
  name: CommonIdentifier;
  description?: CommonDescription;
  command: CommonArgv1;
  /**
   * before_activate runs in a one-off container from the new image before traffic switches (PRD §16.3 step 8).
   */
  phase?: "before_activate" | "after_activate";
  /**
   * Duration such as 30s, 5m, 1h or 1h30m.
   */
  timeout?: string;
  /**
   * True for migrations and seeders. Triggers the backup policy.
   */
  touches_database?: boolean;
}
/**
 * Runtimes, extensions and backing services the app needs, resolved against a catalogue version (PRD §13.4).
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "Dependencies".
 */
export interface Dependencies {
  $schema?: CommonSchemaRef;
  /**
   * Version of the schema this file follows. Integer, increases by one for every schema change (see the schemas specification §4).
   */
  schema_version: 1;
  /**
   * The catalogue bundle these selections were resolved against, e.g. 2026.11.1.
   */
  catalogue_version: string;
  runtimes: {
    php?: DependenciesRuntime;
    node?: DependenciesRuntime;
  };
  /**
   * PHP extensions required beyond the catalogue image's defaults, e.g. from composer.json ext-* requirements.
   */
  php_extensions?: string[];
  /**
   * @maxItems 10
   */
  services?:
    | []
    | [DependenciesService]
    | [DependenciesService, DependenciesService]
    | [DependenciesService, DependenciesService, DependenciesService]
    | [DependenciesService, DependenciesService, DependenciesService, DependenciesService]
    | [DependenciesService, DependenciesService, DependenciesService, DependenciesService, DependenciesService]
    | [
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService
      ]
    | [
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService
      ]
    | [
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService
      ]
    | [
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService
      ]
    | [
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService,
        DependenciesService
      ];
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "DependenciesRuntime".
 */
export interface DependenciesRuntime {
  /**
   * What the app declares (composer.json require.php, package.json engines.node, .nvmrc).
   */
  constraint?: string;
  constraint_source?: CommonRelativePath;
  /**
   * The version VELTRIX builds and deploys with. Must satisfy the constraint (semantic rule D001).
   */
  selected: string;
  /**
   * patch: follow patch releases from catalogue updates automatically; minor: also offer minor updates; manual: never change without the user.
   */
  update_policy?: "patch" | "minor" | "manual";
}
/**
 * Pipeline definition (PRD §15). Read from the commit being built. Stages form a DAG through depends_on. Unknown fields are rejected.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "Pipeline".
 */
export interface Pipeline {
  $schema?: CommonSchemaRef;
  /**
   * Version of the schema this file follows. Integer, increases by one for every schema change (see the schemas specification §4).
   */
  schema_version: 1;
  name: string;
  description?: CommonDescription;
  /**
   * Default: manual only.
   *
   * @maxItems 20
   */
  triggers?:
    | []
    | [PipelineTrigger]
    | [PipelineTrigger, PipelineTrigger]
    | [PipelineTrigger, PipelineTrigger, PipelineTrigger]
    | [PipelineTrigger, PipelineTrigger, PipelineTrigger, PipelineTrigger]
    | [PipelineTrigger, PipelineTrigger, PipelineTrigger, PipelineTrigger, PipelineTrigger]
    | [PipelineTrigger, PipelineTrigger, PipelineTrigger, PipelineTrigger, PipelineTrigger, PipelineTrigger]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ]
    | [
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger,
        PipelineTrigger
      ];
  /**
   * Values applied to every stage that doesn't set its own.
   */
  defaults?: {
    /**
     * A catalogue image (catalogue:<id>), or an image reference. Production releases require catalogue images or digest-pinned references (semantic rule P020).
     *
     * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
     * via the `definition` "CommonImageRef".
     */
    image?: CommonImageRef & CommonImageRef1;
    timeout?: CommonDuration;
    runner?: PipelineRunner;
    resources?: PipelineResources;
  };
  /**
   * Pipeline-scoped secrets (vault scope: project pipeline, not an environment). Stages may only use secrets declared here (semantic rule P010).
   *
   * @maxItems 100
   */
  secrets?: {
    name: CommonEnvVarName;
    description?: CommonDescription;
  }[];
  /**
   * What happens when a run is triggered while another run of this pipeline is active.
   */
  concurrency?: "queue" | "cancel_previous" | "skip";
  /**
   * @minItems 1
   * @maxItems 100
   */
  stages: [PipelineStage, ...PipelineStage[]];
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineResources".
 */
export interface PipelineResources {
  memory_mb?: number;
  cpus?: number;
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineStageBase".
 */
export interface PipelineStageBase {
  id: CommonIdentifier;
  name?: string;
  description?: CommonDescription;
  type: string;
  depends_on?: CommonIdentifier[];
  when?: PipelineWhen;
  timeout?: CommonDuration;
  /**
   * The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed.
   */
  allow_failure?: boolean;
}
/**
 * Conditions. All given conditions must hold. Structured, not an expression language, so the visual editor can always show it.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineWhen".
 */
export interface PipelineWhen {
  branches?: PipelineBranchList;
  /**
   * @minItems 1
   */
  events?: ["manual" | "git_poll" | "git_hook" | "schedule", ...("manual" | "git_poll" | "git_hook" | "schedule")[]];
  /**
   * Run only if a file matching one of these globs changed compared with the last successful run of this stage.
   *
   * @minItems 1
   */
  paths_changed?: [CommonGlobPattern, ...CommonGlobPattern[]];
  /**
   * on_success (default): all dependencies succeeded. on_failure: at least one failed. always: regardless.
   */
  status?: "on_success" | "on_failure" | "always";
}
/**
 * Fields shared by stages that run commands in a container.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineContainerStageBase".
 */
export interface PipelineContainerStageBase {
  /**
   * A catalogue image (catalogue:<id>), or an image reference. Production releases require catalogue images or digest-pinned references (semantic rule P020).
   *
   * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
   * via the `definition` "CommonImageRef".
   */
  image?: CommonImageRef & CommonImageRef1;
  /**
   * @minItems 1
   * @maxItems 50
   */
  commands?: [CommonShellCommand, ...CommonShellCommand[]];
  workdir?: CommonRelativePath;
  env?: PipelineEnvMap;
  /**
   * @maxItems 50
   */
  secrets?: PipelineStageSecret[];
  /**
   * @maxItems 5
   */
  services?:
    | []
    | [PipelineServiceContainer]
    | [PipelineServiceContainer, PipelineServiceContainer]
    | [PipelineServiceContainer, PipelineServiceContainer, PipelineServiceContainer]
    | [PipelineServiceContainer, PipelineServiceContainer, PipelineServiceContainer, PipelineServiceContainer]
    | [
        PipelineServiceContainer,
        PipelineServiceContainer,
        PipelineServiceContainer,
        PipelineServiceContainer,
        PipelineServiceContainer
      ];
  /**
   * Directories persisted between runs in per-project cache volumes (e.g. vendor, node_modules).
   *
   * @maxItems 10
   */
  cache?:
    | []
    | [CommonRelativePath]
    | [CommonRelativePath, CommonRelativePath]
    | [CommonRelativePath, CommonRelativePath, CommonRelativePath]
    | [CommonRelativePath, CommonRelativePath, CommonRelativePath, CommonRelativePath]
    | [CommonRelativePath, CommonRelativePath, CommonRelativePath, CommonRelativePath, CommonRelativePath]
    | [
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath
      ]
    | [
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath
      ]
    | [
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath
      ]
    | [
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath
      ]
    | [
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath,
        CommonRelativePath
      ];
  artifacts?: PipelineArtifacts;
  reports?: PipelineReports;
  /**
   * none, internal (service containers only) or egress (internet). Defaults per stage type: Engine Service Specification §11.2.
   */
  network?: "none" | "internal" | "egress";
  resources?: PipelineResources;
  retry?: PipelineRetry;
  runner?: PipelineRunner;
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineEnvMap".
 */
export interface PipelineEnvMap {
  [k: string]: string | number | boolean;
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineServiceContainer".
 */
export interface PipelineServiceContainer {
  /**
   * Lower-case identifier: stage IDs, process names, service names, environment names, target names.
   */
  name: string;
  /**
   * A catalogue image (catalogue:<id>), or an image reference. Production releases require catalogue images or digest-pinned references (semantic rule P020).
   *
   * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
   * via the `definition` "CommonImageRef".
   */
  image: CommonImageRef & CommonImageRef1;
  env?: PipelineEnvMap;
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineArtifacts".
 */
export interface PipelineArtifacts {
  /**
   * Named artefacts this stage outputs. "workspace" means the worktree state after the stage. Others are paths.
   */
  produces?: (
    | "workspace"
    | {
        name: CommonIdentifier;
        path: CommonRelativePath;
      }
  )[];
  /**
   * Artefacts from upstream stages, by name. The producing stage must be an ancestor (semantic rule P008).
   */
  consumes?: string[];
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineReports".
 */
export interface PipelineReports {
  junit?: CommonGlobPattern[];
  coverage?: CommonGlobPattern[];
  /**
   * JSON output of composer, npm, pnpm or Yarn audit, for the vulnerability findings and the readiness check (E18-08). A missing or unreadable report means the audit didn't run.
   */
  audit?: CommonGlobPattern[];
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "PipelineRetry".
 */
export interface PipelineRetry {
  max: number;
  /**
   * failure: any non-zero exit. infrastructure: only engine/runtime errors marked retryable (image pull, network).
   */
  on?: "failure" | "infrastructure";
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "EnvironmentDomain".
 */
export interface EnvironmentDomain {
  host: string;
  primary?: boolean;
  redirect_to_primary?: boolean;
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "EnvironmentSecretDeclaration".
 */
export interface EnvironmentSecretDeclaration {
  name: CommonEnvVarName;
  description?: CommonDescription;
  /**
   * A required secret without a value in the vault fails readiness.
   */
  required?: boolean;
  /**
   * env: environment variable in the app's .env. file: a file mounted at /run/secrets/<NAME>.
   */
  as?: "env" | "file";
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "EnvironmentBackupPolicy".
 */
export interface EnvironmentBackupPolicy {
  before_migrations?: boolean;
  keep?: number;
  verify?: "basic" | "test_restore";
  /**
   * Optional copy to S3-compatible storage. Credentials are secrets referenced by name.
   */
  offsite?: {
    endpoint_secret?: CommonEnvVarName;
    bucket: string;
    prefix?: string;
    credentials_secret: CommonEnvVarName;
  };
}
/**
 * Readiness and approval policies (FR-16). Omitted values take the defaults for the environment kind.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "EnvironmentPolicies".
 */
export interface EnvironmentPolicies {
  require_approval?: boolean;
  approval_expires?: CommonDuration;
  tests_not_run?: EnvironmentCheckPolicy;
  tests_failed?: EnvironmentCheckPolicy;
  vulnerabilities?: {
    block_at?: "critical" | "high" | "moderate" | "low" | "never";
  };
  audit_not_run?: EnvironmentCheckPolicy;
  missing_secrets?: EnvironmentCheckPolicy;
  /**
   * Lower-case identifier: stage IDs, process names, service names, environment names, target names.
   */
  key_drift_against?: string;
  key_drift?: EnvironmentCheckPolicy;
  destructive_migrations?: "block" | "require_approval_and_backup" | "warn";
  unknown_risk_migrations?: "require_approval" | "warn";
  unpinned_images?: EnvironmentCheckPolicy;
  /**
   * What to do when activation needs a short restart (no zero-downtime switch).
   */
  downtime_restart?: "require_approval" | "warn" | "ignore";
}
/**
 * Which template versions generated which files, so upgrades can be offered as a diff and hand edits detected (FR-25). JSON despite the .lock extension. Written only by the engine.
 *
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "TemplatesLock".
 */
export interface TemplatesLock {
  $schema?: CommonSchemaRef;
  /**
   * Version of the schema this file follows. Integer, increases by one for every schema change (see the schemas specification §4).
   */
  schema_version: 1;
  templates: TemplatesLockTemplateEntry[];
}
/**
 * This interface was referenced by `VeltrixConfigFiles`'s JSON-Schema
 * via the `definition` "TemplatesLockTemplateEntry".
 */
export interface TemplatesLockTemplateEntry {
  /**
   * Template ID from a pack, e.g. laravel/dockerfile, node/compose, caddy/site.
   */
  id: string;
  version: string;
  /**
   * SHA-256 of the canonical template inputs (profile, dependency and environment values used).
   */
  inputs_hash?: string;
  /**
   * @minItems 1
   */
  files: [
    {
      path: CommonRelativePath;
      /**
       * Hash of the file as generated. A different hash on disk means it was edited by hand.
       */
      sha256: string;
      /**
       * generated: managed by VELTRIX. ejected: the user took ownership; VELTRIX never overwrites it and offers upgrades as a suggestion only.
       */
      status?: "generated" | "ejected";
    },
    ...{
      path: CommonRelativePath;
      /**
       * Hash of the file as generated. A different hash on disk means it was edited by hand.
       */
      sha256: string;
      /**
       * generated: managed by VELTRIX. ejected: the user took ownership; VELTRIX never overwrites it and offers upgrades as a suggestion only.
       */
      status?: "generated" | "ejected";
    }[]
  ];
}

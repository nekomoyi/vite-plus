import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

import type { createCLI } from 'vitest/node';
import { z } from 'zod';

const maxMetadataSize = 1024 * 1024;

function validFlag(flag: string): boolean {
  return flag.startsWith('--')
    ? flag.length - 2 <= 256 && /^--[A-Za-z0-9][A-Za-z0-9._-]*$/.test(flag)
    : /^-[A-Za-z0-9]$/.test(flag);
}

type CLI = ReturnType<typeof createCLI>;

export interface OptionMetadata {
  flags: Array<string>;
  description: string;
  valueMode: 'none' | 'required' | 'optional';
}

export interface TestCompletionMetadata {
  schemaVersion: 1;
  vitePlusVersion: string;
  vitestVersion: string;
  globalOptions: Array<OptionMetadata>;
  commands: Array<{
    name: string;
    options: Array<OptionMetadata>;
  }>;
}

function primaryFlag(option: OptionMetadata): string {
  const flag = option.flags.find((flag) => flag.startsWith('--'));
  if (!flag) {
    throw new Error('Missing primary Vitest option flag');
  }
  return flag;
}

/** Keep CLI spelling: CAC normalizes `--no-color` to the name `color`. */
export function extractCompletionMetadata(
  cli: Pick<CLI, 'globalCommand' | 'commands'>,
  vitePlusVersion: string,
  vitestVersion: string,
): TestCompletionMetadata {
  function option(value: CLI['globalCommand']['options'][number]): OptionMetadata {
    const modes = [value.isBoolean === true, value.required === true, value.required === false];
    if (modes.filter(Boolean).length !== 1) {
      throw new Error(`Unsupported Vitest option arity: ${value.rawName}`);
    }
    // Match only flag declarations. Removing bracketed placeholders would break
    // nested syntax such as `--inspect [[host:]port]`.
    const flags = Array.from(
      value.rawName.matchAll(/(?:^|,\s*)(--?[^\s,]+)/g),
      (match) => match[1],
    );
    const primary = flags.find((flag) => flag.startsWith('--'));
    // CAC camelizes the top-level key only, preserving nested property names.
    for (const flag of flags.filter((name) => name.startsWith('--'))) {
      const kebab = flag.replace(/^[^.]+/, (key) =>
        key.replaceAll(/[a-z][A-Z]/g, (pair) => pair[0] + '-' + pair[1].toLowerCase()),
      );
      if (!flags.includes(kebab)) {
        flags.push(kebab);
      }
      if (value.isBoolean && !kebab.startsWith('--no-')) {
        const negative = '--no-' + kebab.slice(2);
        if (!flags.includes(negative)) {
          flags.push(negative);
        }
      }
    }
    if (
      !primary ||
      flags.length > 16 ||
      flags.some((flag) => !validFlag(flag)) ||
      Buffer.byteLength(value.description ?? '') > 16_384
    ) {
      throw new Error(`Unsupported Vitest option declaration: ${value.rawName}`);
    }
    // Vitest also accepts a bare --browser to enable browser mode.
    const optionalBoolean = primary.includes('.') && /<boolean\b/.test(value.rawName);
    const requiresValue = value.required && primary !== '--browser' && !optionalBoolean;
    return {
      flags,
      description: value.description ?? '',
      valueMode: value.isBoolean ? 'none' : requiresValue ? 'required' : 'optional',
    };
  }

  const metadata: TestCompletionMetadata = {
    schemaVersion: 1,
    vitePlusVersion,
    vitestVersion,
    globalOptions: cli.globalCommand.options.map(option),
    commands: cli.commands.map((command) => ({
      name: command.name,
      options: command.options.map(option),
    })),
  };
  if (metadata.commands.length > 64 || metadata.globalOptions.length > 2048) {
    throw new Error('Vitest completion metadata exceeds schema limits');
  }
  const names = new Set<string>();
  for (const command of metadata.commands) {
    if (
      !/^[A-Za-z0-9-]*$/.test(command.name) ||
      command.name.length > 64 ||
      names.has(command.name) ||
      command.options.length > 2048
    ) {
      throw new Error(`Unsupported Vitest command declaration: ${command.name}`);
    }
    names.add(command.name);
  }
  const globals = new Map<string, OptionMetadata>();
  for (const scope of [
    metadata.globalOptions,
    ...metadata.commands.map((command) => command.options),
  ]) {
    const flags = new Set<string>();
    for (const option of scope) {
      for (const flag of option.flags) {
        if (flags.has(flag)) {
          throw new Error(`Duplicate Vitest option flag: ${flag}`);
        }
        flags.add(flag);
      }
      const primary = primaryFlag(option);
      if (scope === metadata.globalOptions) {
        globals.set(primary, option);
      } else {
        const inherited = globals.get(primary);
        if (
          inherited &&
          (inherited.flags.join(',') !== option.flags.join(',') ||
            inherited.valueMode !== option.valueMode)
        ) {
          throw new Error(`Incompatible inherited Vitest option: ${primary}`);
        }
      }
    }
  }
  for (const command of metadata.commands) {
    const merged = new Map(globals);
    for (const option of command.options) {
      merged.set(primaryFlag(option), option);
    }
    const flags = new Set<string>();
    for (const option of merged.values()) {
      for (const flag of option.flags) {
        if (flags.has(flag)) {
          throw new Error(`Conflicting inherited Vitest option flag: ${flag}`);
        }
        flags.add(flag);
      }
    }
  }
  if (Buffer.byteLength(JSON.stringify(metadata, null, 2) + '\n') > maxMetadataSize) {
    throw new Error('Vitest completion metadata exceeds schema limits');
  }
  return metadata;
}

function hasCreateCLI(runner: unknown): runner is { createCLI: typeof createCLI } {
  return (
    !!runner &&
    typeof runner === 'object' &&
    'createCLI' in runner &&
    typeof runner.createCLI === 'function'
  );
}

async function readVersion(file: string): Promise<string> {
  const data: unknown = JSON.parse(await readFile(file, 'utf8'));
  if (
    !data ||
    typeof data !== 'object' ||
    !('version' in data) ||
    typeof data.version !== 'string' ||
    data.version.length === 0
  ) {
    throw new Error(`Missing package version in ${file}`);
  }
  return data.version;
}

/** Generate after tsdown and shim synchronization have finished cleaning dist. */
export async function writeTestCompletionMetadata(
  packageDir: string,
  expectedVitestVersion: string,
): Promise<TestCompletionMetadata> {
  const require = createRequire(join(packageDir, 'package.json'));
  const vitePlusVersion = await readVersion(join(packageDir, 'package.json'));
  const vitestVersion = await readVersion(require.resolve('vitest/package.json'));
  if (vitestVersion !== expectedVitestVersion) {
    throw new Error(`Expected vitest@${expectedVitestVersion}, found ${vitestVersion}`);
  }
  // Resolve from the same CLI package that owns the runner dependency.
  const runner: unknown = await import(pathToFileURL(require.resolve('vitest/node')).href);
  if (!hasCreateCLI(runner)) {
    throw new Error('Vitest does not export createCLI');
  }
  const metadata = extractCompletionMetadata(runner.createCLI(), vitePlusVersion, vitestVersion);
  const directory = join(packageDir, 'dist/completion');
  await mkdir(directory, { recursive: true });
  await writeFile(join(directory, 'test.json'), `${JSON.stringify(metadata, null, 2)}\n`);
  return metadata;
}

const description = z
  .string()
  .refine((s) => Buffer.byteLength(s) <= 16_384)
  .optional();
const valueHint = z.enum(['dirPath', 'filePath', 'anyPath']).optional();
const provider = z
  .enum(['packages', 'dependencies', 'tasks', 'bins', 'envScopes', 'envVersions'])
  .optional();
const commandName = z.string().regex(/^[A-Za-z0-9][A-Za-z0-9-]{0,63}$/);
const possibleValue = z.string().regex(/^[A-Za-z0-9._-]{1,256}$/);
const cliOption = z
  .strictObject({
    flags: z.array(z.string().refine(validFlag)).min(1).max(16),
    valueMode: z.enum(['none', 'required', 'optional']).optional(),
    repeatable: z.boolean().optional(),
    valueHint,
    provider,
    possibleValues: z.array(possibleValue).max(256).optional(),
    description,
  })
  .refine(
    (opt) =>
      (opt.valueMode ?? 'none') !== 'none' ||
      (!opt.valueHint && !opt.provider && !opt.possibleValues?.length),
  );

const positional = z.strictObject({
  name: z.string().regex(/^[A-Za-z0-9_]{1,64}$/),
  valueHint,
  provider,
  multiple: z.boolean().optional(),
  last: z.boolean().optional(),
  trailing: z.boolean().optional(),
  description,
});

function unique(values: Array<string>): boolean {
  return new Set(values).size === values.length;
}

// The binding currently delegates one level of subcommands (hooks and cache).
const cliCommand = z.strictObject({
  name: commandName,
  aliases: z.array(commandName).max(16).optional(),
  about: description,
  options: z
    .array(cliOption)
    .max(2048)
    .refine((opts) => unique(opts.flatMap((o) => o.flags)))
    .optional(),
  positionals: z
    .array(positional)
    .max(64)
    .refine(
      (args) =>
        unique(args.map((a) => a.name)) &&
        args.every(
          (arg, i) =>
            (i === args.length - 1 || !(arg.multiple || arg.last || arg.trailing)) &&
            (!arg.trailing || (arg.multiple && !arg.last)),
        ),
    )
    .optional(),
});

function uniqueCommands(commands: Array<z.infer<typeof cliCommand>>): boolean {
  return unique(commands.flatMap((cmd) => [cmd.name, ...(cmd.aliases ?? [])]));
}

const cliSource = z.strictObject({
  commands: z
    .array(
      cliCommand.extend({
        subcommands: z.array(cliCommand).max(64).refine(uniqueCommands).optional(),
      }),
    )
    .max(64)
    .refine(uniqueCommands),
});

export function hostBindingPath(packageDir: string): string {
  const { platform, arch } = process;
  let suffix = `${platform}-${arch}`;
  if (platform === 'linux') {
    const { header } = z
      .object({
        header: z.object({ glibcVersionRuntime: z.string().optional() }),
      })
      .parse(process.report.getReport());
    suffix += header.glibcVersionRuntime ? '-gnu' : '-musl';
  } else if (platform === 'win32') {
    suffix += '-msvc';
  }
  return resolve(packageDir, 'binding', `vite-plus.${suffix}.node`);
}

export async function writeCliCompletionMetadata(packageDir: string) {
  // The generated loader can fall back to an installed binding from another release.
  const require = createRequire(import.meta.url);
  const binding = z
    .object({
      exportCliCompletionMetadata: z.function({ output: z.string() }),
    })
    .parse(require(hostBindingPath(packageDir)));
  return writeCliCompletionMetadataFromJson(packageDir, binding.exportCliCompletionMetadata());
}

export async function writeCliCompletionMetadataFromJson(packageDir: string, rawJson: string) {
  const result = cliSource.safeParse(JSON.parse(rawJson));
  if (!result.success) {
    throw new Error(`Invalid CLI completion metadata: ${result.error.message}`);
  }
  const vitePlusVersion = await readVersion(join(packageDir, 'package.json'));
  const metadata = { schemaVersion: 1, vitePlusVersion, commands: result.data.commands };
  const json = JSON.stringify(metadata, null, 2) + '\n';
  if (Buffer.byteLength(json) > maxMetadataSize) {
    throw new Error('CLI completion metadata exceeds schema limits');
  }
  const directory = join(packageDir, 'dist/completion');
  await mkdir(directory, { recursive: true });
  await writeFile(join(directory, 'cli.json'), json);
  return metadata;
}

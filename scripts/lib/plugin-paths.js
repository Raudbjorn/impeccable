import fs from 'fs';
import path from 'path';

/**
 * Rewrite project-relative script paths for the plugin subtree (issue #523).
 *
 * The ./plugin subtree is a verbatim copy of the dist/claude-code output,
 * where {{scripts_path}} resolves to `.claude/skills/impeccable/scripts`,
 * a path relative to the user's project. Run from the plugin cache, that
 * path points at whatever the project has installed: a plugin-only user
 * gets MODULE_NOT_FOUND, and a dual-install user silently runs the
 * project's (possibly older) skill copy.
 *
 * No literal path survives installation (the plugin cache location varies
 * per machine and per plugin version), so skill and reference markdown
 * uses the `<skill-base-dir>` form SKILL.md's Setup step 1 already leads
 * with: the runtime shows the skill's loaded base directory when it loads
 * the skill, and scripts resolve against that. Agent files cannot use the
 * token (a spawned agent never loads SKILL.md) and get the
 * ${CLAUDE_PLUGIN_ROOT} variable instead; see PLUGIN_AGENT_SCRIPTS_PATH.
 */

// The resolved {{scripts_path}} in dist/claude-code output, fixed by the
// Claude Code transformer's configDir (.claude) + skill name (impeccable).
export const CLAUDE_PROJECT_SCRIPTS_PATH = '.claude/skills/impeccable/scripts';

export const PLUGIN_SCRIPTS_PATH = '<skill-base-dir>/scripts';

// The project-path rule pre-approves a path inside the user's project, the
// one place the plugin must NOT run scripts from. No replacement rule
// exists: a wildcard pattern such as `node */skills/impeccable/scripts/*`
// auto-approves any same-shaped path anywhere on disk, and frontmatter has
// no variable bound to the loaded plugin root (CLAUDE_PLUGIN_ROOT is
// hook-only). The plugin copy drops the rule and script runs go through
// the normal Bash confirmation.
export const PROJECT_ALLOWED_TOOLS_LINE = `  - Bash(node ${CLAUDE_PROJECT_SCRIPTS_PATH}/*)\n`;

// Setup step 1's second sentence names the project path as the fallback
// when the runtime reports no base directory. A plugin install has no
// working project fallback (that path is the bug this rewrite exists to
// fix), and every instruction in the plugin copy already carries the
// token, so the sentence loses its fallback clause.
const SETUP_FALLBACK_TEXT =
  'That base directory resolves every `node .claude/skills/impeccable/scripts/...` command in this skill and its references, ' +
  'and `.claude/skills/impeccable/scripts` is the fallback only when the runtime reports no base directory.';
const SETUP_PLUGIN_TEXT =
  'Every `node "<skill-base-dir>/scripts/..."` command in this skill and its references resolves against that base directory.';

// Agent files are subagent system prompts: a spawned agent never loads
// SKILL.md, so Setup's <skill-base-dir> token is undefined in the one
// context that must act on it (review finding). Claude Code's per-prompt
// ${CLAUDE_PLUGIN_ROOT} substitution is documented but anthropics/claude-code#65768
// observed spawned subagents receiving the literal, so it cannot be the
// load-bearing mechanism here. The parent (the build thread, which loaded
// SKILL.md and resolved {{scripts_path}} to an absolute path on its own
// cwd) passes that absolute path to the spawned agent directly in the
// spawn prompt; the agent's input contract reads it as the IMPECCABLE_SCRIPTS_PATH
// value, and every script command in the agent file resolves through it.
// A shell- or env-var handoff is not used: spawned agents do not share
// shell state with the parent and do not always inherit the parent's
// environment. Grok Build's spawn prompt carries the same value at the
// same name; scripts/lib/plugin-paths.js carries one path form for both
// harnesses on purpose. AGENT_PATH_NOTE says the same thing inside the
// generated agent file, for a reader who only ever sees that file.
export const PLUGIN_AGENT_SCRIPTS_PATH = '<impeccable-scripts-path>';

// The parent-supplied absolute path arrives in the agent's input contract
// as the IMPECCABLE_SCRIPTS_PATH field (the asset producer's existing
// "skill scripts path" wording). The agent file's path note names this
// contract and instructs the agent to refuse any script call when the
// field is missing rather than guessing a path.
export const AGENT_SCRIPTS_PATH_FIELD = 'IMPECCABLE_SCRIPTS_PATH';

// Appended once at the end of an agent file. It explains, in the one file
// a plugin reader sees, that script paths resolve against the
// parent-supplied field and what the agent must do when the field is
// missing. It must not name the <skill-base-dir> token literally:
// verifyPluginAgentRewrite() rejects that string in agent files, which is
// exactly the check that keeps this rewrite honest.
export const AGENT_PATH_NOTE =
  '\n\nScript paths above resolve against the ' + AGENT_SCRIPTS_PATH_FIELD +
  ' field in your input contract, which the build thread fills with the absolute path to this ' +
  "skill's scripts directory before spawning you. Use it as the literal prefix of every script " +
  'command. If the field is missing, refuse every script command and ask the parent to re-spawn ' +
  'you with the field set; never substitute a guessed path. The skill reference docs resolve the ' +
  'same scripts against the skill base directory Setup defines. The two forms are the loader ' +
  'contract, not drift.\n';

// Appended as its own sentence after the embed instruction. The
// parent-supplied path keeps the embed command reachable for the agent,
// but the manifest can still pick up a `<asset>.prompt.txt` sidecar when
// the script is unreachable. Same contract as the previous
// CLAUDE_PLUGIN_ROOT-era fallback; the rewrite still anchors on the
// embed sentence's closing backtick and the period that follows it.
export const AGENT_EMBED_FALLBACK =
  ' When that script path is unreachable in your environment, write the same prompt to ' +
  '`<asset>.prompt.txt` beside the asset and note it in your manifest so the parent can embed it.';

/**
 * Rewrite one markdown file's content for the plugin subtree. Pure, so the
 * unit suite can pin every rewrite without a build.
 */
export function rewritePluginMarkdown(content) {
  return content
    // Order matters: the allowed-tools line contains the project path, so
    // remove it before the generic path replacement rewrites it into a
    // line the removal no longer matches.
    .replaceAll(PROJECT_ALLOWED_TOOLS_LINE, '')
    .replaceAll(SETUP_FALLBACK_TEXT, SETUP_PLUGIN_TEXT)
    .replaceAll(CLAUDE_PROJECT_SCRIPTS_PATH, PLUGIN_SCRIPTS_PATH)
    // <skill-base-dir> expands to a real path at run time, and an unquoted
    // path with spaces splits before node sees it. Quote every command's
    // script argument, including the token-form commands SKILL.src.md
    // carries natively (Setup step 1). Runs after the path replacement so
    // one pattern covers both origins; already-quoted forms don't match.
    .replace(/node <skill-base-dir>\/scripts\/([^\s`"]+)/g, 'node "<skill-base-dir>/scripts/$1"');
}

export function rewritePluginAgentMarkdown(content) {
  const rewritten = content
    .replaceAll(CLAUDE_PROJECT_SCRIPTS_PATH, PLUGIN_AGENT_SCRIPTS_PATH)
    // A tree that was rewritten under the previous contract still ships
    // the ${CLAUDE_PLUGIN_ROOT} literal until a rebuild re-runs this
    // rewrite. Collapse that literal back to the placeholder form so the
    // verifier stops complaining and a stale tree converges in one pass.
    .replaceAll('${CLAUDE_PLUGIN_ROOT}/skills/impeccable/scripts', PLUGIN_AGENT_SCRIPTS_PATH)
    .replaceAll('${CLAUDE_PLUGIN_ROOT}', PLUGIN_AGENT_SCRIPTS_PATH)
    // Quote every script argument including the placeholder form, so the
    // same anchor works whether the source sentence was already rewritten
    // to {{scripts_path}} or still carries the project-relative path. An
    // unquoted path with spaces splits before node sees it.
    .replace(
      /node <impeccable-scripts-path>\/([^\s`"]+)/g,
      'node "<impeccable-scripts-path>/$1"',
    )
    // The embed-prompt instruction keeps its own sidecar fallback: the
    // parent's manifest can pick up a `<asset>.prompt.txt` sidecar when
    // the script is unreachable, even with the parent-supplied path. The
    // anchor stays "closing backtick, then text up to the first period".
    .replace(
      /(`node "<impeccable-scripts-path>\/embed-prompt\.mjs"[^`]*`[^.]*\.)/g,
      `$1${AGENT_EMBED_FALLBACK}`,
    );
  // Idempotent: the tree rewrite copies from source each build, but a rerun
  // over already-rewritten output must not stack a second copy of the note.
  // Detect either the current note or the previous ${CLAUDE_PLUGIN_ROOT}-era
  // note so a rerun over a tree that's been through the previous contract
  // still converges to one note.
  const trimmed = AGENT_PATH_NOTE.trim();
  const legacyMarker = 'Script paths above resolve against `$CLAUDE_PLUGIN_ROOT`';
  if (rewritten.includes(trimmed) || rewritten.includes(legacyMarker)) {
    // Strip any legacy note so only the current note remains at end of file.
    const withoutLegacy = rewritten.includes(legacyMarker)
      ? rewritten.replace(new RegExp('\\n*\\nScript paths above resolve against `\\$CLAUDE_PLUGIN_ROOT`[\\s\\S]*$'), '')
      : rewritten;
    return withoutLegacy.replace(/\s*$/, AGENT_PATH_NOTE);
  }
  return rewritten.replace(/\s*$/, AGENT_PATH_NOTE);
}

/**
 * Fail the build when an agent file's rewrite no longer holds: a
 * project-relative scripts path, the skill-base-dir token, or the
 * previous review's ${CLAUDE_PLUGIN_ROOT} literal survived the rewrite,
 * or an embed instruction lost its sidecar fallback because the source
 * sentence the anchor keys on was reworded. Loud beats a silent no-op,
 * same contract as verifyPluginSkillRewrite.
 */
export function verifyPluginAgentRewrite(agentPath) {
  const content = fs.readFileSync(agentPath, 'utf-8');
  if (content.includes(CLAUDE_PROJECT_SCRIPTS_PATH) || content.includes('<skill-base-dir>')) {
    throw new Error(
      `Plugin rewrite drift: ${agentPath} references a scripts path a spawned agent cannot ` +
      'resolve (the project-relative form or the <skill-base-dir> token). Agent files must ' +
      'carry the <impeccable-scripts-path> placeholder; see rewritePluginAgentMarkdown (issue #523).',
    );
  }
  if (content.includes('${CLAUDE_PLUGIN_ROOT}')) {
    throw new Error(
      `Plugin rewrite drift: ${agentPath} still carries a literal ${'$'}{CLAUDE_PLUGIN_ROOT} ` +
      'reference. The plugin-root variable does not expand reliably in spawned agent prompts ' +
      '(anthropics/claude-code#65768); the placeholder form in scripts/lib/plugin-paths.js ' +
      'is the only supported path contract for agent files (issue #523).',
    );
  }
  // The placeholder's script path is checked shape-wise so the rewrites
  // never silently truncate a script name. The match covers the path
  // through the closing quote of the same command; an early sentence break
  // or a missing closing quote lands here.
  for (const match of content.matchAll(/<impeccable-scripts-path>\/(\S*)/g)) {
    if (!/^[A-Za-z0-9._-]+\.mjs"/.test(match[1])) {
      throw new Error(
        `Plugin rewrite drift: ${agentPath} has a truncated script path ` +
        `(<impeccable-scripts-path>/${match[1]}). A replacement in ` +
        'scripts/lib/plugin-paths.js spliced into the middle of a command; check the source ' +
        'sentence shape against the anchors there (issue #523).',
      );
    }
  }
  if (content.includes('embed-prompt.mjs') && !content.includes(AGENT_EMBED_FALLBACK)) {
    throw new Error(
      `Plugin rewrite drift: ${agentPath} carries an embed instruction without the sidecar ` +
      "fallback sentence. The source sentence no longer matches the anchor in " +
      'scripts/lib/plugin-paths.js (issue #523); update the fallback anchor to the new wording.',
    );
  }
}

/**
 * Fail the build when the copied SKILL.md no longer matches the rewrite.
 * The fallback-sentence replacement keys on the exact Setup step 1 text; if
 * SKILL.src.md rewords it, replaceAll silently no-ops and the plugin ships
 * the project path as its fallback. Loud beats wrong: the build stops here
 * so plugin-paths.js gets updated alongside the source.
 */
export function verifyPluginSkillRewrite(skillMdPath) {
  const content = fs.readFileSync(skillMdPath, 'utf-8');
  if (!content.includes(SETUP_PLUGIN_TEXT)) {
    throw new Error(
      `Plugin rewrite drift: ${skillMdPath} is missing the <skill-base-dir> resolution sentence. ` +
      "SKILL.src.md's Setup step 1 fallback sentence no longer matches the replacement in " +
      'scripts/lib/plugin-paths.js (issue #523); update SETUP_FALLBACK_TEXT to the new wording.',
    );
  }
  if (content.includes('Bash(node ')) {
    throw new Error(
      `Plugin rewrite drift: ${skillMdPath} still pre-approves a node script path. ` +
      "SKILL.src.md's allowed-tools entry no longer matches the removal in " +
      'scripts/lib/plugin-paths.js (issue #523); the plugin ships no node pre-approval.',
    );
  }
  if (content.includes(CLAUDE_PROJECT_SCRIPTS_PATH)) {
    throw new Error(
      `Plugin rewrite drift: ${skillMdPath} still contains the project-relative scripts path ` +
      `(${CLAUDE_PROJECT_SCRIPTS_PATH}). A wording or path shape in SKILL.src.md slipped past ` +
      'the replacements in scripts/lib/plugin-paths.js (issue #523); the plugin copy must not ' +
      "reference the project's scripts directory.",
    );
  }
}

/**
 * Apply a rewrite to every .md file under dir, recursively. Defaults to
 * the skill rewrite; the agents directory passes rewritePluginAgentMarkdown.
 * Script files are left alone: the only project-relative paths in them
 * (hook-admin.mjs) install project-scoped hooks via ${CLAUDE_PROJECT_DIR},
 * which is that command's actual job.
 */
export function rewritePluginMarkdownTree(dir, rewrite = rewritePluginMarkdown) {
  if (!fs.existsSync(dir)) return;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const entryPath = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      rewritePluginMarkdownTree(entryPath, rewrite);
    } else if (entry.name.endsWith('.md')) {
      const original = fs.readFileSync(entryPath, 'utf-8');
      const rewritten = rewrite(original);
      if (rewritten !== original) fs.writeFileSync(entryPath, rewritten);
    }
  }
}

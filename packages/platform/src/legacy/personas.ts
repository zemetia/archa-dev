import { PERSONA_COLORS, personaColor } from '@archa/protocol';

/*
 * Session names, same scheme as ArchaDev v1: every conversation works on the canvas under a random
 * two-word name, so parallel sessions of one agent stay apart in cursor tags, chat badges and history.
 */

const ADJECTIVES = [
  'Swift', 'Quiet', 'Bright', 'Amber', 'Cobalt', 'Velvet', 'Lucky', 'Nimble', 'Brave', 'Calm',
  'Clever', 'Golden', 'Hidden', 'Jade', 'Keen', 'Lunar', 'Misty', 'Noble', 'Polar', 'Rapid',
  'Rustic', 'Silver', 'Solar', 'Steady', 'Sunny', 'Tidal', 'Vivid', 'Wild', 'Witty', 'Zesty',
] as const;
const NOUNS = [
  'Heron', 'Falcon', 'Otter', 'Lynx', 'Fox', 'Panda', 'Raven', 'Koi', 'Badger', 'Gecko',
  'Ibis', 'Jaguar', 'Kestrel', 'Lemur', 'Marten', 'Narwhal', 'Ocelot', 'Puffin', 'Quokka', 'Robin',
  'Sparrow', 'Tapir', 'Wren', 'Yak', 'Bison', 'Crane', 'Dingo', 'Egret', 'Finch', 'Hare',
] as const;

const pick = <T>(list: readonly T[], random: () => number): T => list[Math.floor(random() * list.length)] as T;

/**
 * A random name not in `taken`. Prefers a colour slot none of the `active` sessions use, so sessions
 * working side by side get different cursor colours (falls back to a numbered name after many tries).
 */
export function randomPersona(
  taken: Iterable<string> = [],
  active: Iterable<string> = [],
  random: () => number = Math.random,
): string {
  const activeNames = [...active].filter(Boolean);
  const used = new Set([...taken, ...activeNames].filter(Boolean));
  const colours = new Set(activeNames.map(personaColor));
  let fallback: string | null = null;
  for (let i = 0; i < 200; i++) {
    const name = `${pick(ADJECTIVES, random)} ${pick(NOUNS, random)}`;
    if (used.has(name)) continue;
    if (!colours.has(personaColor(name)) || colours.size >= PERSONA_COLORS) return name;
    fallback ??= name;
  }
  return fallback ?? `${pick(ADJECTIVES, random)} ${pick(NOUNS, random)} ${used.size + 1}`;
}

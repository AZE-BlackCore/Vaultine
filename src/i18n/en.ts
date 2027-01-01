/**
 * English dictionary entry point.
 * Split into `en.core.ts` (app shell, vault, views) and `en.extra.ts`
 * (extension popup and anything added later); keys are the Chinese source strings.
 */
import { EN_CORE } from './en.core'

export const EN: Record<string, string> = {
  ...EN_CORE,
}

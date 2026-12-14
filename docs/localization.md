# Localization

Locales: `apps/desktop/src/i18n/en.json` (source) and `vi.json`. Use `t('section.key')` with literal keys.

Tests enforce that both files have identical keys and `{{placeholders}}`, that every literal `t('...')` key exists, and that all backend codes (rule ids, consequences, reject reasons, warnings, errors, outcomes) have strings.

The `system` language follows the OS locale (Vietnamese when it starts with `vi`, English otherwise).

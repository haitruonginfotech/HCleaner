export interface AppError {
  code: string;
  message: string;
}

/** Normalises whatever `invoke` rejected with into `{ code, message }`. */
export function toAppError(e: unknown): AppError {
  if (e && typeof e === 'object' && 'code' in e && typeof (e as AppError).code === 'string') {
    const err = e as Partial<AppError>;
    return { code: err.code as string, message: String(err.message ?? '') };
  }
  if (typeof e === 'string') return { code: 'internal', message: e };
  if (e instanceof Error) return { code: 'internal', message: e.message };
  return { code: 'internal', message: 'Unknown error' };
}

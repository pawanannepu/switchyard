// Protocol errors as text for people.

import { ErrorCode, RpcError } from "@switchyard/protocol";

/** The engine's message, which is written for people. */
export function errorText(error: unknown): string {
  if (error instanceof RpcError) return error.message;
  if (error instanceof Error) return error.message;
  return String(error);
}

/** Whether an error has this protocol code. */
export function hasCode(error: unknown, code: keyof typeof ErrorCode): boolean {
  return error instanceof RpcError && error.code === ErrorCode[code];
}

// Logins, users and API tokens, the log of race control's commands and the
// web addresses that may call with a token.

import { limits } from '../limits';
import type { Schemas } from './schemas';

export type Role = Schemas['Role'];

export const roles: readonly Role[] = ['admin', 'race_control'];

/** The shortest password the service accepts. */
export const MIN_PASSWORD_CHARS = limits.password_chars_min;

export type User = Schemas['User'];

/** An API token for programs, without its secret. */
export type ApiToken = Schemas['ApiToken'];

/** A new API token with its secret, shown only once. */
export type NewApiToken = Schemas['NewApiToken'];

/** Where this browser stands; `setup`: no user exists yet, create the
 * first administrator. */
export type Me = Schemas['Me'];

/** Who gave a command: a user, or a program with an API token. */
export type CommandGiver = Schemas['CommandGiver'];
export type CommandRun = Schemas['CommandRun'];
export type LoggedCommand = Schemas['LoggedCommand'];
/** The start button at the track that gave a command, or whose press was
 * refused. */
export type CommandButton = Schemas['CommandButton'];
/** An entry of the log of race control's commands. */
export type CommandLogEntry = Schemas['CommandLogEntry'];
export type CommandLogPage = Schemas['CommandLogPage'];

/** The longest the log of commands is kept, in days, short of forever. */
export const MAX_KEEP_DAYS = limits.command_log_keep_days;

// Logins, users and API tokens, the log of race control's commands and the
// web addresses that may call with a token.

import { ApiBase } from './request';
import type { Schemas } from './schemas';

export type Role = Schemas['Role'];

export const roles: readonly Role[] = ['admin', 'race_control'];

/** The shortest password the service accepts. */
export const MIN_PASSWORD_CHARS = 8;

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
/** An entry of the log of race control's commands. */
export type CommandLogEntry = Schemas['CommandLogEntry'];
export type CommandLogPage = Schemas['CommandLogPage'];

/** The longest the log of commands is kept, in days, short of forever. */
export const MAX_KEEP_DAYS = 3650;

export class UsersApi extends ApiBase {
  me(): Promise<Me> {
    return this.request('GET', '/api/me');
  }

  /** Creates the first administrator and logs them in. */
  setup(name: string, password: string): Promise<Me> {
    return this.request('POST', '/api/setup', { name, password } satisfies Schemas['Credentials']);
  }

  login(name: string, password: string): Promise<Me> {
    return this.request('POST', '/api/login', { name, password } satisfies Schemas['Credentials']);
  }

  logout(): Promise<void> {
    return this.request('POST', '/api/logout');
  }

  changePassword(current: string, next: string): Promise<void> {
    return this.request('PUT', '/api/me/password', {
      current_password: current,
      new_password: next,
    } satisfies Schemas['PasswordChange']);
  }

  users(): Promise<User[]> {
    return this.request('GET', '/api/users');
  }

  createUser(name: string, password: string, role: Role): Promise<User> {
    return this.request('POST', '/api/users', {
      name,
      password,
      role,
    } satisfies Schemas['NewUser']);
  }

  deleteUser(id: number): Promise<void> {
    return this.request('DELETE', `/api/users/${id}`);
  }

  tokens(): Promise<ApiToken[]> {
    return this.request('GET', '/api/tokens');
  }

  /** Makes an API token; `expiresInDays` `null`: it never expires. */
  createToken(name: string, role: Role, expiresInDays: number | null): Promise<NewApiToken> {
    return this.request('POST', '/api/tokens', {
      name,
      role,
      expires_in_days: expiresInDays,
    } satisfies Schemas['NewTokenInput']);
  }

  revokeToken(id: number): Promise<void> {
    return this.request('DELETE', `/api/tokens/${id}`);
  }

  /** Race control's commands, newest first: the latest, or those before
   * entry `before`. Race control and administrators. */
  commandLog(before?: number): Promise<CommandLogPage> {
    const query = before === undefined ? '' : `?before=${before}`;
    return this.request('GET', `/api/command-log${query}`);
  }

  /** How many days the log of commands is kept; `null`: for good.
   * Administrators only. */
  async commandLogKeepDays(): Promise<number | null> {
    const settings: Schemas['CommandLogSettings'] = await this.request(
      'GET',
      '/api/settings/command-log',
    );
    return settings.keep_days;
  }

  /** Changes how long the log is kept and removes older entries at once;
   * answers it as saved. */
  async setCommandLogKeepDays(days: number | null): Promise<number | null> {
    const settings: Schemas['CommandLogSettings'] = await this.request(
      'PUT',
      '/api/settings/command-log',
      { keep_days: days } satisfies Schemas['CommandLogSettings'],
    );
    return settings.keep_days;
  }

  /** The web addresses whose pages may call every endpoint with an API
   * token. Administrators logged in only. */
  async corsOrigins(): Promise<string[]> {
    const settings: Schemas['CorsSettings'] = await this.request('GET', '/api/settings/cors');
    return settings.origins;
  }

  /** Replaces the allowed web addresses; answers them as saved. */
  async setCorsOrigins(origins: string[]): Promise<string[]> {
    const settings: Schemas['CorsSettings'] = await this.request('PUT', '/api/settings/cors', {
      origins,
    } satisfies Schemas['CorsSettings']);
    return settings.origins;
  }

  setRole(id: number, role: Role): Promise<User> {
    return this.request('PUT', `/api/users/${id}/role`, { role } satisfies Schemas['RoleChange']);
  }

  /** Sets another user's password (administrators only); their sessions end. */
  setPassword(id: number, password: string): Promise<void> {
    return this.request('PUT', `/api/users/${id}/password`, {
      password,
    } satisfies Schemas['PasswordSet']);
  }
}

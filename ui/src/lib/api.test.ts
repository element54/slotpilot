import { describe, expect, it } from 'vitest'
import { Api, ApiError, apiErrorText } from './api'
import { translate } from './i18n'

interface Call {
  url: string
  init: RequestInit
}

/** An Api whose requests are recorded and answered with `response`. */
function fakeApi(response: () => Response | Promise<Response>) {
  const calls: Call[] = []
  const api = new Api(async (url, init) => {
    calls.push({ url: String(url), init: init ?? {} })
    return response()
  })
  return { api, calls }
}

const json = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  })

describe('Api', () => {
  it('reads where the browser stands', async () => {
    const { api, calls } = fakeApi(() => json(200, { state: 'setup' }))
    expect(await api.me()).toEqual({ state: 'setup' })
    expect(calls[0].url).toBe('/api/me')
    expect(calls[0].init.method).toBe('GET')
  })

  it('sends JSON bodies', async () => {
    const user = { id: 1, name: 'Anna', role: 'admin' }
    const { api, calls } = fakeApi(() => json(200, { state: 'logged_in', user }))
    expect(await api.login('Anna', 'secret-1')).toEqual({ state: 'logged_in', user })
    expect(calls[0]).toEqual({
      url: '/api/login',
      init: {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: 'Anna', password: 'secret-1' }),
        credentials: 'same-origin',
      },
    })
  })

  it('uses the user endpoints', async () => {
    const { api, calls } = fakeApi(() => new Response(null, { status: 204 }))
    await api.deleteUser(3)
    await api.logout()
    await api.changePassword('old-password', 'new-password')
    await api.setPassword(4, 'set-by-admin')
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'DELETE /api/users/3',
      'POST /api/logout',
      'PUT /api/me/password',
      'PUT /api/users/4/password',
    ])
    expect(calls[2].init.body).toBe(
      JSON.stringify({ current_password: 'old-password', new_password: 'new-password' }),
    )
    expect(calls[3].init.body).toBe(JSON.stringify({ password: 'set-by-admin' }))
  })

  it('knows that admins cannot delete themselves', async () => {
    const { api } = fakeApi(() => json(409, { error: 'own_account' }))
    expect(await api.deleteUser(1).catch((e: ApiError) => e.code)).toBe('own_account')
  })

  it('turns refusals into errors with their code', async () => {
    const { api } = fakeApi(() => json(429, { error: 'too_many_attempts', retry_after_s: 4 }))
    const error = await api.login('Anna', 'wrong').catch((e: unknown) => e)
    expect(error).toBeInstanceOf(ApiError)
    expect((error as ApiError).code).toBe('too_many_attempts')
    expect((error as ApiError).retryAfterS).toBe(4)
  })

  it('reports unreadable refusals as internal and lost connections as network', async () => {
    const broken = fakeApi(() => new Response('oops', { status: 502 }))
    expect(await broken.api.me().catch((e: ApiError) => e.code)).toBe('internal')
    const offline = fakeApi(() => {
      throw new TypeError('Failed to fetch')
    })
    expect(await offline.api.me().catch((e: ApiError) => e.code)).toBe('network')
  })
})

describe('apiErrorText', () => {
  it('explains the error in the language, with its details', () => {
    const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
      translate('en', key, params)
    expect(apiErrorText(new ApiError('too_many_attempts', 4), t)).toBe(
      'Too many failed attempts. Try again in 4 s.',
    )
    expect(apiErrorText(new ApiError('password_too_short'), t)).toBe(
      'The password needs at least 8 characters.',
    )
    expect(apiErrorText(new Error('boom'), t)).toBe('Something went wrong in the service.')
  })
})

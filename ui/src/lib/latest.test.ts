import { describe, expect, it } from 'vitest';
import { Latest } from './latest';

describe('Latest', () => {
  it('takes only the answer to the latest request', () => {
    const requests = new Latest();
    const first = requests.begin();
    expect(first()).toBe(true);
    const second = requests.begin();
    expect(first()).toBe(false);
    expect(second()).toBe(true);
  });

  it('drops every request when its answer is no longer wanted', () => {
    const requests = new Latest();
    const asked = requests.begin();
    requests.drop();
    expect(asked()).toBe(false);
    expect(requests.begin()()).toBe(true);
  });
});

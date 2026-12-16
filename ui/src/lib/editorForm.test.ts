import { describe, expect, it } from 'vitest';
import { EditorForm } from './editorForm.svelte';

describe('editor form', () => {
  it('is dirty only while it differs from what was filled', () => {
    const model = { name: 'Anna', members: [1, 2] };
    const form = new EditorForm(() => model);
    expect(form.dirty).toBe(false);
    model.name = 'Anne';
    expect(form.dirty).toBe(true);
    model.name = 'Anna';
    expect(form.dirty).toBe(false);
    model.members = [2, 1];
    expect(form.dirty).toBe(true);
  });

  it('takes a new baseline when filled', async () => {
    let model = { name: '' };
    const form = new EditorForm(() => model);
    model = { name: 'Bert' };
    expect(form.dirty).toBe(true);
    await form.filled();
    expect(form.dirty).toBe(false);
  });

  it('asks no more once leaving was confirmed, until filled again', () => {
    const model = { name: 'Anna' };
    const form = new EditorForm(() => model);
    model.name = 'Anne';
    form.giveUp();
    expect(form.dirty).toBe(false);
    form.clean();
    model.name = 'Annie';
    expect(form.dirty).toBe(true);
  });

  it('saves once at a time and is clean after a save that worked', async () => {
    const model = { name: 'Anna' };
    const form = new EditorForm(() => model);
    model.name = 'Anne';
    let finish: (saved: boolean) => void = () => {};
    let runs = 0;
    const work = () => {
      runs += 1;
      return new Promise<boolean>((resolve) => (finish = resolve));
    };
    const first = form.save(work);
    expect(form.saving).toBe(true);
    expect(await form.save(work)).toBe(false);
    expect(runs).toBe(1);
    finish(true);
    expect(await first).toBe(true);
    expect(form.saving).toBe(false);
    expect(form.dirty).toBe(false);
  });

  it('stays dirty after a save that failed, and may save again', async () => {
    const model = { name: 'Anna' };
    const form = new EditorForm(() => model);
    model.name = 'Anne';
    expect(await form.save(async () => false)).toBe(false);
    expect(form.dirty).toBe(true);
    await expect(
      form.save(async () => {
        throw new Error('down');
      }),
    ).rejects.toThrow('down');
    expect(form.saving).toBe(false);
    expect(await form.save(() => true)).toBe(true);
    expect(form.dirty).toBe(false);
  });
});

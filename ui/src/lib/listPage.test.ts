import { describe, expect, it, vi } from 'vitest';
import { EditorForm } from './editorForm.svelte';
import { EditorFill, ListPage } from './listPage.svelte';
import type { Editor } from './menu';

describe('list page', () => {
  it('loads, then counts as loaded', async () => {
    const reload = vi.fn(async () => {});
    const page = new ListPage(reload, String);
    expect(page.loaded).toBe(false);
    expect(await page.change()).toBe(true);
    expect(reload).toHaveBeenCalledOnce();
    expect(page.loaded).toBe(true);
    expect(page.error).toBeNull();
  });

  it('reloads after a change that failed and keeps its error', async () => {
    const reload = vi.fn(async () => {});
    const page = new ListPage(reload, (reason) => `failed: ${String(reason)}`);
    page.notice = 'imported';
    const ok = await page.change(async () => {
      throw 'busy';
    });
    expect(ok).toBe(false);
    expect(reload).toHaveBeenCalledOnce();
    expect(page.error).toBe('failed: busy');
    expect(page.notice).toBeNull();
  });

  it('loads again without a change and keeps what is shown', async () => {
    const reload = vi.fn(async () => {});
    const page = new ListPage(reload, String);
    page.error = 'not found';
    await page.refresh();
    expect(reload).toHaveBeenCalledOnce();
    expect(page.loaded).toBe(true);
    expect(page.error).toBe('not found');
  });

  it('says why loading again failed', async () => {
    const page = new ListPage(async () => {
      throw 'down';
    }, String);
    page.notice = 'imported';
    await page.refresh();
    expect(page.error).toBe('down');
    expect(page.loaded).toBe(false);
  });

  it('says why loading failed and is not loaded', async () => {
    const page = new ListPage(async () => {
      throw 'down';
    }, String);
    expect(await page.change()).toBe(true);
    expect(page.error).toBe('down');
    expect(page.loaded).toBe(false);
  });
});

describe('editor fill', () => {
  const edit = (id: string): Editor => ({ kind: 'edit', id });

  it('waits for the list, then fills once per editor', () => {
    const fill = vi.fn(() => true);
    const editors = new EditorFill({ unknown: () => {} });
    editors.follow(edit('1'), false, fill);
    expect(fill).not.toHaveBeenCalled();
    expect(editors.ready).toBe(false);
    editors.follow(edit('1'), true, fill);
    editors.follow(edit('1'), true, fill);
    expect(fill).toHaveBeenCalledOnce();
    expect(editors.ready).toBe(true);
    editors.follow(edit('2'), true, fill);
    expect(fill).toHaveBeenCalledTimes(2);
  });

  it('fills the same editor anew after the table was shown', () => {
    const fill = vi.fn(() => true);
    const editors = new EditorFill({ unknown: () => {} });
    editors.follow({ kind: 'new' }, true, fill);
    editors.follow(null, true, fill);
    expect(editors.ready).toBe(false);
    editors.follow({ kind: 'new' }, true, fill);
    expect(fill).toHaveBeenCalledTimes(2);
  });

  it('hands an editor it does not know on', () => {
    const unknown = vi.fn();
    const editors = new EditorFill({ unknown });
    editors.follow(edit('9'), true, () => false);
    expect(unknown).toHaveBeenCalledOnce();
    expect(editors.ready).toBe(false);
  });

  it('takes the filled form as clean', () => {
    let model = { name: '' };
    const form = new EditorForm(() => model);
    const editors = new EditorFill({ unknown: () => {}, form });
    editors.follow(edit('1'), true, () => {
      model = { name: 'Anna' };
      return true;
    });
    expect(form.dirty).toBe(false);
  });
});

import { ComponentFixture, TestBed } from '@angular/core/testing';
import { FormControl } from '@angular/forms';
import { PhysicalPosition } from '@tauri-apps/api/dpi';
import type { Webview } from '@tauri-apps/api/webview';
import { open } from '@tauri-apps/plugin-dialog';
import { vi } from 'vitest';
import { PacUrlInputComponent } from './pac-url-input.component';

const { onDragDropEvent } = vi.hoisted(() => ({
  onDragDropEvent: vi.fn<Webview['onDragDropEvent']>(),
}));
vi.mock('@tauri-apps/api/webview', () => ({ getCurrentWebview: () => ({ onDragDropEvent }) }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));

describe('PacUrlInputComponent', () => {
  let component: PacUrlInputComponent;
  let fixture: ComponentFixture<PacUrlInputComponent>;

  beforeEach(async () => {
    onDragDropEvent.mockReset().mockResolvedValue(vi.fn());
    await TestBed.configureTestingModule({
      imports: [PacUrlInputComponent]
    })
      .compileComponents();

    fixture = TestBed.createComponent(PacUrlInputComponent);
    fixture.componentRef.setInput('pacUrlControl', new FormControl('', { nonNullable: true }));
    component = fixture.componentInstance;
    await fixture.whenStable();
  });

  it('sets the PAC URL from the file picker', async () => {
    vi.mocked(open).mockResolvedValueOnce('/config/proxy.pac');
    await component.openFile();
    expect(component.pacUrlControl().value).toBe('file:///config/proxy.pac');
  });

  it('keeps the existing URL when the picker is cancelled', async () => {
    const url = 'https://proxy.example/proxy.pac';
    component.pacUrlControl().setValue(url);
    vi.mocked(open).mockResolvedValueOnce(null);
    await component.openFile();
    expect(component.pacUrlControl().value).toBe(url);
  });

  it.each([
    { inside: true, file: 'proxy.dat', accepted: true },
    { inside: false, file: 'proxy.dat', accepted: false },
    { inside: true, file: 'notes.txt', accepted: false },
  ])('handles a drop of $file with inside=$inside', ({ inside, file, accepted }) => {
    const host = fixture.nativeElement as HTMLElement;
    const target = inside ? host.querySelector('input') : document.body;
    // jsdom has no layout engine. Supply the element under the cursor.
    Object.defineProperty(document, 'elementFromPoint', { configurable: true, value: () => target });
    try {
      const [handleDrop] = onDragDropEvent.mock.calls[0];
      handleDrop({
        event: 'tauri://drag-drop',
        id: 1,
        payload: { type: 'drop', paths: ['/config/' + file], position: new PhysicalPosition(10, 20) },
      });
      expect(component.pacUrlControl().value).toBe(accepted ? 'file:///config/' + file : '');
      expect(component.pacUrlControl().dirty).toBe(accepted);
    } finally {
      Reflect.deleteProperty(document, 'elementFromPoint');
    }
  });
});

import { ComponentFixture, TestBed } from '@angular/core/testing';
import { MatDialogRef } from '@angular/material/dialog';
import { MatSnackBar } from '@angular/material/snack-bar';
import { vi } from 'vitest';
import { CommandService } from '../../../services/command.service';
import { FlowTestingComponent } from './flow-testing.component';

describe('FlowTestingComponent', () => {
  let component: FlowTestingComponent;
  let fixture: ComponentFixture<FlowTestingComponent>;
  const testConnection = vi.fn<CommandService['testConnection']>();
  const open = vi.fn();
  const close = vi.fn();

  beforeEach(async () => {
    vi.clearAllMocks();
    localStorage.removeItem('tested-url');
    await TestBed.configureTestingModule({
      imports: [FlowTestingComponent],
      providers: [
        { provide: MatDialogRef, useValue: { close } },
        { provide: CommandService, useValue: { testConnection } },
        { provide: MatSnackBar, useValue: { open } },
      ],
    })
      .compileComponents();

    fixture = TestBed.createComponent(FlowTestingComponent);
    component = fixture.componentInstance;
    await fixture.whenStable();
  });

  afterEach(() => {
    vi.useRealTimers();
    localStorage.removeItem('tested-url');
  });

  it('remembers the last URL after the debounce and closes the dialog', async () => {
    vi.useFakeTimers();
    const url = 'https://example.test/health';
    component.flowTestingForm.controls.url.setValue(url);
    await vi.advanceTimersByTimeAsync(500);
    fixture.detectChanges();
    expect(localStorage.getItem('tested-url')).toBe(url);
    component.close();
    expect(close).toHaveBeenCalledOnce();
  });

  it('ignores empty submissions and duplicate clicks while testing', async () => {
    await component.testConnection();
    expect(testConnection).not.toHaveBeenCalled();
    component.flowTestingForm.controls.url.setValue('https://example.test');
    testConnection.mockResolvedValueOnce({ stage: 'httpRequest', status: 200 });
    const pending = component.testConnection();
    await component.testConnection();
    await pending;
    expect(testConnection).toHaveBeenCalledOnce();
  });

  it('shows a fallback message for unexpected errors', async () => {
    component.flowTestingForm.controls.url.setValue('https://example.test');
    testConnection.mockRejectedValueOnce(new Error('IPC failure'));
    await component.testConnection();
    expect(open).toHaveBeenCalledWith('Connection test failed.', 'Close', expect.anything());
  });

  it.each([200, 302, 404, 502, 503])('shows HTTP %i with the corresponding snackbar style', async (status) => {
    component.flowTestingForm.controls.url.setValue('https://example.test/path');
    testConnection.mockResolvedValueOnce({ stage: 'httpRequest', status });
    await component.testConnection();
    expect(testConnection).toHaveBeenLastCalledWith('https://example.test/path');
    expect(open).toHaveBeenLastCalledWith(`Connection test returned HTTP ${String(status)} from httpRequest`, 'Close', {
      panelClass: status >= 400 ? ['app-snackbar', 'fail'] : ['app-snackbar'],
      duration: 4000,
    });
  });

  it('identifies a 502 received during CONNECT', async () => {
    component.flowTestingForm.controls.url.setValue('https://example.test/path');
    testConnection.mockResolvedValueOnce({ stage: 'proxyConnect', status: 502 });
    await component.testConnection();
    expect(open).toHaveBeenLastCalledWith('Connection test returned HTTP 502 from proxyConnect', 'Close', {
      panelClass: ['app-snackbar', 'fail'],
      duration: 4000,
    });
  });

  it('reports a transport failure and allows another test', async () => {
    component.flowTestingForm.controls.url.setValue('https://example.test');
    testConnection.mockRejectedValueOnce('Connection test timed out.');
    await component.testConnection();
    expect(open).toHaveBeenLastCalledWith('Connection test timed out.', 'Close', expect.anything());
    expect(component.testing()).toBe(false);
  });
});

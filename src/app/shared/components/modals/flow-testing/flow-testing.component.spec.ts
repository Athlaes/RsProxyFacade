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

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [FlowTestingComponent],
      providers: [
        { provide: MatDialogRef, useValue: { close: vi.fn() } },
        { provide: CommandService, useValue: { testConnection } },
        { provide: MatSnackBar, useValue: { open } },
      ],
    })
      .compileComponents();

    fixture = TestBed.createComponent(FlowTestingComponent);
    component = fixture.componentInstance;
    await fixture.whenStable();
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

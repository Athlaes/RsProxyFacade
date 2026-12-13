import { ComponentFixture, TestBed } from '@angular/core/testing';
import { FormControl } from '@angular/forms';
import { MatSnackBar } from '@angular/material/snack-bar';
import { afterEach, vi } from 'vitest';
import { HostPortInputComponent } from './host-port-input.component';

describe('HostPortInputComponent', () => {
  let component: HostPortInputComponent;
  let fixture: ComponentFixture<HostPortInputComponent>;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [HostPortInputComponent],
      providers: [{ provide: MatSnackBar, useValue: { open: vi.fn() } }],
    })
      .compileComponents();

    fixture = TestBed.createComponent(HostPortInputComponent);
    fixture.componentRef.setInput('hostControl', new FormControl('localhost', { nonNullable: true }));
    fixture.componentRef.setInput('portControl', new FormControl(3128, { nonNullable: true }));
    component = fixture.componentInstance;
    await fixture.whenStable();
  });

  afterEach(() => vi.unstubAllGlobals());

  it('round-trips an IPv6 proxy URL through paste and copy', () => {
    const url = 'http://[::1]:3128';
    const paste = new Event('paste', { cancelable: true });
    Object.defineProperty(paste, 'clipboardData', { value: { getData: () => url } });
    component.portControl().setValue(80);
    const element = fixture.nativeElement as HTMLElement;
    element.querySelector('input')?.dispatchEvent(paste);

    expect(paste.defaultPrevented).toBe(true);
    expect(component.hostControl().value).toBe('::1');
    expect(component.portControl().value).toBe(3128);

    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal('navigator', { clipboard: { writeText } });
    component.copyToClipBoard();
    expect(writeText).toHaveBeenCalledWith(url);
  });

  it('should create', () => {
    expect(component).toBeTruthy();
  });
});

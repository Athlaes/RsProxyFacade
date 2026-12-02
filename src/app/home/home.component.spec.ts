import { ComponentFixture, TestBed } from '@angular/core/testing';
import { HomeComponent } from './home.component';
import { CommandService } from '../shared/services/command.service';
import { vi } from 'vitest';

describe('HomeComponent', () => {
  let component: HomeComponent;
  let fixture: ComponentFixture<HomeComponent>;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [HomeComponent]
    })
      .compileComponents();

    fixture = TestBed.createComponent(HomeComponent);
    component = fixture.componentInstance;
    await fixture.whenStable();
  });

  it('should create', () => {
    expect(component).toBeTruthy();
  });
});

describe('Automatic server startup', () => {
  afterEach(() => { localStorage.clear(); });

  it.each([true, false])('waits for the exposed PAC server (PAC succeeds: %s)', async succeeds => {
    localStorage.setItem('server_form_proxy_mode', 'Pac');
    localStorage.setItem('server_form_proxy_use_exposed_pac_server', 'true');
    localStorage.setItem('server_pac_form_proxy_pac_url', 'example.pac');
    let finishPac!: (value: string) => void;
    let failPac!: (error: string) => void;
    const pacResult = new Promise<string>((resolve, reject) => {
      finishPac = resolve;
      failPac = reject;
    });
    const commands = {
      getPreferences: vi.fn().mockResolvedValue({ categories: [{ parameters: [{ id: 'startProxyServerOnAppStart', value: true }] }] }),
      getProxyServerStatus: vi.fn().mockResolvedValue('fail'),
      getPacServerStatus: vi.fn().mockResolvedValue('fail'),
      startProxyPacServer: vi.fn(() => pacResult),
      startProxyServer: vi.fn().mockResolvedValue({}),
    };
    TestBed.configureTestingModule({ imports: [HomeComponent], providers: [{ provide: CommandService, useValue: commands }] });
    const fixture = TestBed.createComponent(HomeComponent);
    fixture.detectChanges();
    await vi.waitFor(() => { expect(commands.startProxyPacServer).toHaveBeenCalledTimes(1); });
    expect(commands.startProxyServer).not.toHaveBeenCalled();
    if (succeeds) finishPac('started');
    else failPac('PAC startup failed');
    await fixture.whenStable();
    if (succeeds) {
      await vi.waitFor(() => { expect(commands.startProxyServer).toHaveBeenCalledWith({
        host: 'localhost', port: 3128, proxyMode: { pac: { url: 'http://localhost:3129/proxy.pac' } },
      }); });
    } else {
      expect(commands.startProxyServer).not.toHaveBeenCalled();
    }
  });
});

import { TestBed } from '@angular/core/testing';
import { CommandService } from './command.service';
import { invoke } from '@tauri-apps/api/core';
import { vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

describe('CommandService', () => {
  let service: CommandService;

  beforeEach(() => {
    TestBed.configureTestingModule({});
    service = TestBed.inject(CommandService);
  });

  it('passes the URL to Tauri and returns the status with its stage', async () => {
    const url = 'https://example.test';
    const result = { stage: 'proxyConnect', status: 502 };
    vi.mocked(invoke).mockResolvedValueOnce(result);
    await expect(service.testConnection(url)).resolves.toEqual(result);
    expect(invoke).toHaveBeenCalledWith('test_connection', { url });
  });
});

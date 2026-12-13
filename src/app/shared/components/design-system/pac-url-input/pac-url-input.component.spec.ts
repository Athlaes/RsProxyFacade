import { ComponentFixture, TestBed } from '@angular/core/testing';
import { FormControl } from '@angular/forms';
import { vi } from 'vitest';
import { PacUrlInputComponent } from './pac-url-input.component';

vi.mock('@tauri-apps/api/webview', () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(vi.fn()) }),
}));

describe('PacUrlInputComponent', () => {
  let component: PacUrlInputComponent;
  let fixture: ComponentFixture<PacUrlInputComponent>;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [PacUrlInputComponent]
    })
      .compileComponents();

    fixture = TestBed.createComponent(PacUrlInputComponent);
    fixture.componentRef.setInput('pacUrlControl', new FormControl('', { nonNullable: true }));
    component = fixture.componentInstance;
    await fixture.whenStable();
  });

  it('should create', () => {
    expect(component).toBeTruthy();
  });
});

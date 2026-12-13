import { ComponentFixture, TestBed } from '@angular/core/testing';
import { HostPortInputComponent } from './host-port-input.component';

describe('HostPortInputComponent', () => {
  let component: HostPortInputComponent;
  let fixture: ComponentFixture<HostPortInputComponent>;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [HostPortInputComponent]
    })
      .compileComponents();

    fixture = TestBed.createComponent(HostPortInputComponent);
    component = fixture.componentInstance;
    await fixture.whenStable();
  });

  it('should create', () => {
    expect(component).toBeTruthy();
  });
});

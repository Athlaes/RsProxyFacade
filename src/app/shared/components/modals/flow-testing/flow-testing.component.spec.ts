import { ComponentFixture, TestBed } from '@angular/core/testing';
import { FlowTestingComponent } from './flow-testing.component';

describe('FlowTestingComponent', () => {
  let component: FlowTestingComponent;
  let fixture: ComponentFixture<FlowTestingComponent>;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [FlowTestingComponent]
    })
      .compileComponents();

    fixture = TestBed.createComponent(FlowTestingComponent);
    component = fixture.componentInstance;
    await fixture.whenStable();
  });

  it('should create', () => {
    expect(component).toBeTruthy();
  });
});

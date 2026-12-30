Feature: Tokio harness suspension failure propagation
  Scenario: An async step error after suspending stops the scenario
    Given a tokio harness world with an empty event log
    When a fallible async step suspends and fails
    Then the failure stops the scenario before this step

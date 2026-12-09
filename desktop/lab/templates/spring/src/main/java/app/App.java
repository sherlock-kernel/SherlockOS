package app;

import org.springframework.boot.SpringApplication;
import org.springframework.boot.autoconfigure.SpringBootApplication;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.RestController;

@SpringBootApplication
@RestController
public class App {
    private final JdbcTemplate db;

    public App(JdbcTemplate db) {
        this.db = db;
    }

    public static void main(String[] args) {
        SpringApplication.run(App.class, args);
    }

    /** http://localhost:8080/ : the app, and the database it reaches. */
    @GetMapping("/")
    public String hello() {
        String version = db.queryForObject("select version()", String.class);
        return "Hello from {{name}}! " + version + "\n";
    }
}
